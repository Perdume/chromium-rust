#!/bin/sh
# Optional reference comparison. No C++ is required by the Rust build.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
renderer="$ref/third_party/blink/renderer"
sed -n '/^  static constexpr float Epsilon()/p' "$renderer/platform/geometry/layout_unit.h" >"$tmp/epsilon.inc"
sed -n '/^static bool HandleNegativeMediaFeatureValue(/,/^}/p
        /^bool CompareValue(/,/^}/p
        /^bool CompareDoubleValue(/,/^}/p' "$renderer/core/css/media_query_evaluator.cc" \
  | sed '/^bool CompareValue(/i template <typename T>' >"$tmp/methods.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/media-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_MEDIA_VECTORS="$tmp/vectors" cargo test --locked -p blink-media query::tests::compare_media -- --exact --ignored --nocapture
