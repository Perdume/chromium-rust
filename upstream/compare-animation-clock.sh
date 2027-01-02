#!/bin/sh
# Compare frame and task time updates with Blink AnimationClock.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/animation/animation_clock.cc"
sed -n '/^constexpr base::TimeDelta kApproximateFrameTime = /p; /^unsigned AnimationClock::currently_running_task_/p; /^void AnimationClock::UpdateTime(/,/^}/p; /^base::TimeTicks AnimationClock::CurrentTime(/,/^}/p' "$src" > "$tmp/clock.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/animation-clock-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_ANIMATION_CLOCK="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml --bin chromium-rust-js timers::frames::animation_clock::tests::blink_animation_clock -- --exact --ignored --nocapture
