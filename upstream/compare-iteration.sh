#!/bin/sh
# Isolate Blink iteration progress and direction in a millisecond timeline.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
verified=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$verified" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$verified/third_party/blink/renderer/core/animation/timing_calculations.cc"
sed -n '/^double TimingCalculations::TimingCalculationEpsilon(/,/^}/p; /^AnimationTimeDelta TimingCalculations::TimeTolerance(/,/^}/p; /^bool TimingCalculations::IsWithinAnimationTime/,/^}/p; /^std::optional<double> TimingCalculations::CalculateOverallProgress(/,/^}/p; /^std::optional<double> TimingCalculations::CalculateSimpleIterationProgress(/,/^}/p; /^std::optional<double> TimingCalculations::CalculateCurrentIteration(/,/^}/p; /^bool TimingCalculations::IsCurrentDirectionForwards(/,/^}/p; /^std::optional<double> TimingCalculations::CalculateDirectedProgress(/,/^}/p' "$src" |sed 's/TimingCalculations:://g' > "$tmp/iteration.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/iteration-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_ITERATION_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml --bin chromium-rust-js events::animations::iteration::tests::blink_iteration -- --exact --ignored --nocapture
