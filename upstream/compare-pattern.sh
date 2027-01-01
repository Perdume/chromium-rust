#!/bin/sh
# Run Blink's original pattern, affine dictionary and arc normalization code.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
blink=$ref/third_party/blink/renderer
canvas=$blink/modules/canvas/canvas2d
sed -n '/^Pattern::RepeatMode CanvasPattern::ParseRepetitionType(/,/^}/p' "$canvas/canvas_pattern.cc" >"$tmp/pattern.inc"
sed -n '/^void SetDictionaryMembers(/,/^}/p
        /^bool DOMMatrixReadOnly::ValidateAndFixup2D(/,/^}/p' "$blink/core/geometry/dom_matrix_read_only.cc" >"$tmp/matrix.inc"
sed -n '/^float AdjustEndAngle(/,/^}/p
        /^void CanonicalizeAngle(/,/^}/p' "$canvas/canvas_path.cc" >"$tmp/angles.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/pattern-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
PATTERN_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::pattern_vectors -- --exact --ignored --nocapture
