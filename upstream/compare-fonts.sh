#!/bin/sh
# Use the pinned Blink implementation for the CSS font selection oracle.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
fonts="$ref/third_party/blink/renderer/platform/fonts"
sed -n '/^class PLATFORM_EXPORT FontSelectionValue {/,/^struct FontSelectionRequestKey {/{
    /^struct FontSelectionRequestKey {/!p
}
    /^struct FontSelectionCapabilities {/,/^};/p' "$fonts/font_selection_types.h" >"$tmp/selection.inc"
sed -n '/^class PLATFORM_EXPORT FontSelectionAlgorithm {/,/^};/p' "$fonts/font_selection_algorithm.h" >>"$tmp/selection.inc"
sed -n '/^auto FontSelectionAlgorithm::/,/^}/p
        /^bool FontSelectionAlgorithm::/,/^}/p' "$fonts/font_selection_algorithm.cc" >>"$tmp/selection.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/fonts-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_FONT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::selection::blink_vectors -- --exact --ignored --nocapture
