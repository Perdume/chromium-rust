#!/bin/sh
# Compare the elapsed times observed by JavaScript with Blink timing helpers.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/animation/css/css_animations.cc"
sed -n '/^AnimationTimeDelta StartTimeFromDelay(/,/^}/p; /^AnimationTimeDelta IntervalStart(/,/^}/p; /^AnimationTimeDelta IntervalEnd(/,/^}/p; /^AnimationTimeDelta IterationElapsedTime(/,/^}/p' "$src" > "$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/effect-events-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_EFFECT_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust engine::tests::blink_effect_event_times -- --exact --ignored --nocapture
