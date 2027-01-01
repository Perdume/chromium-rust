#!/bin/sh
# Compile the actual method bodies with a minimal time representation.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source="$ref/third_party/blink/renderer/core/timing/time_clamper"
sed -n '/^  static constexpr int k.*ResolutionMicroseconds/p' "$source.h" >"$tmp/resolution.inc"
sed -n '/^const int64_t kTenLowerDigitsMod/p
        /^base::TimeDelta TimeClamper::ClampTimeResolution(/,/^}/p
        /^inline .* TimeClamper::/,/^}/p' "$source.cc" >"$tmp/methods.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/time-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_TIME_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml timers::clock::tests::compare_time_clamper -- --exact --ignored --nocapture
