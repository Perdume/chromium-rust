#!/bin/sh
# Compare JS time setters against the methods from the pinned Animation class.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/animation/animation.cc"
sed -n '/^std::optional<AnimationTimeDelta> Animation::CalculateStartTime(/,/^}/p; /^std::optional<AnimationTimeDelta> Animation::CalculateCurrentTime(/,/^}/p' "$src" > "$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/playback-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_PLAYBACK_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust engine::tests::blink_playback_times -- --exact --ignored --nocapture
