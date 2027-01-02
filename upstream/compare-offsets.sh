#!/bin/sh
# Compare numeric keyframe offsets on a document timeline.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
verified=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$verified" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$verified/third_party/blink/renderer/core/animation/keyframe_effect_model.cc"
echo 'template <class K>' > "$tmp/offsets.inc"
sed -n '/^Vector<double> KeyframeEffectModelBase::GetComputedOffsets(/,/^}/p' "$src" >> "$tmp/offsets.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/offsets-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_OFFSET_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml --bin chromium-rust-js events::animations::frames::tests::blink_offsets -- --exact --ignored --nocapture
