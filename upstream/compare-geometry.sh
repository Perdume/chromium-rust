#!/bin/sh
# Optional offline differential check. Only this temporary executable uses C++.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
geom="$ref/third_party/blink/renderer/platform/geometry"
# Keep the method bodies from the pinned Chromium files. Supply the narrow
# interfaces they need, without linking the rest of the browser.
sed -n '/^void FloatRoundedRect::Radii::Scale(/,/^}/p
        /^void FloatRoundedRect::Radii::Outset(/,/^}/p
        /^void FloatRoundedRect::ConstrainRadii(/,/^}/p
        /^bool FloatRoundedRect::IsRenderable(/,/^}/p' "$geom/float_rounded_rect.cc" >"$tmp/methods.inc"
sed -n '/^PhysicalSize PhysicalSize::FitToAspectRatio(/,/^}/p' "$geom/physical_size.cc" >>"$tmp/methods.inc"
c++ -std=c++17 -O2 -I"$tmp" "$here/geometry-reference.cc" -o "$tmp/geometry"
"$tmp/geometry" >"$tmp/vectors"
cd "$here/.."
BLINK_GEOMETRY_VECTORS="$tmp/vectors" cargo test --locked --lib blink::differential::compare_geometry -- --exact --ignored --nocapture
