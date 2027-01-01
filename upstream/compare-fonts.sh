#!/bin/sh
# Use the pinned Blink implementation for the CSS weight matching oracle.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fonts="$ref/third_party/blink/renderer/platform/fonts"
sed -n '/^inline constexpr FontSelectionValue kUpperWeightSearchThreshold =/,/;/p
        /^inline constexpr FontSelectionValue kLowerWeightSearchThreshold =/,/;/p' "$fonts/font_selection_types.h" >"$tmp/selection.inc"
sed -n '/^auto FontSelectionAlgorithm::WeightDistance(/,/^}/p' "$fonts/font_selection_algorithm.cc" >>"$tmp/selection.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/fonts-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_FONT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::weight_vectors -- --exact --ignored --nocapture
