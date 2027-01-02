#!/bin/sh
# Compare CSSUnitValue.to() in the distributed worker with Blink's scales.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir="$ref/third_party/blink/renderer"
css="$dir/core/css"
{
    sed -n '/^const double k/p' "$dir/platform/resolution_units.h"
    sed -n '/^const double kCssPixelsPerCentimeter/,/^const double kCssPixelsPerPica/p' "$css/css_resolution_units.h"
    sed -n '/^constexpr double kPiDouble =/p' "$dir/platform/wtf/math_extras.h"
    echo 'struct CSSPrimitiveValue {'
    sed -n '/^  enum class UnitType {/,/^  };/p' "$css/css_primitive_value.h"
    echo 'static double ConversionToCanonicalUnitsScaleFactor(UnitType); };'
    sed -n '/^double CSSPrimitiveValue::ConversionToCanonicalUnitsScaleFactor(/,/^}/p' "$css/css_primitive_value.cc"
} > "$tmp/units.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/css-units-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/units.html"
if [ -z "${CHROMIUM_RUST_TEST_BIN:-}" ]; then
    "$here/../build.sh"
    CHROMIUM_RUST_TEST_BIN="$here/../target/release/chromium-rust"
fi
PATH="" "$CHROMIUM_RUST_TEST_BIN" --headless --file "$tmp/units.html" --virtual-time-budget=0 > "$tmp/result"
grep -x '623 CSS unit conversions matched' "$tmp/result"
