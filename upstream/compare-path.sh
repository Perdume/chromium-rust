#!/bin/sh
# Compile the pinned Skia tangent algorithm with a recording path builder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sk=$ref/third_party/skia
sed -n '/^#define SK_ScalarNearlyZero /p
        /^static inline bool SkScalarNearlyZero(/,/^}/p' "$sk/include/core/SkScalar.h" >"$tmp/arc.inc"
sed -n '/^template <bool use_rsqrt> bool set_point_length(/,/^}/p
        /^bool SkPoint::setLength(float length)/,/^}/p
        /^bool SkPoint::setLength(float x,/,/^}/p' "$sk/src/core/SkPoint.cpp" >>"$tmp/arc.inc"
sed -n '/^SkPathBuilder\& SkPathBuilder::arcTo(SkPoint p1,/,/^}/p' "$sk/src/core/SkPathBuilder.cpp" >>"$tmp/arc.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/path-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
SKIA_PATH_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::path::curves::skia_tangents -- --exact --ignored --nocapture
