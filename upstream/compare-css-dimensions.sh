#!/bin/sh
# Extract the reference type algebra without building or linking Blink.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
{
    echo 'struct CSSPrimitiveValue {'
    sed -n '/^  enum class UnitType {/,/^  };/p' "$css/css_primitive_value.h"
    echo '};'
    sed -n '/^class CORE_EXPORT CSSNumericValueType {/,/^};/p' "$css/cssom/css_numeric_value_type.h"
    sed -n '/^namespace blink {$/,/^}  \/\/ namespace blink$/p' "$css/cssom/css_numeric_value_type.cc" |
        sed '1d;$d'
} > "$tmp/dimensions.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/css-dimensions-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/matrix.html"
if [ -z "${CHROMIUM_RUST_TEST_BIN:-}" ]; then
    "$here/../build.sh"
    CHROMIUM_RUST_TEST_BIN="$here/../target/release/chromium-rust"
fi
PATH="" "$CHROMIUM_RUST_TEST_BIN" --headless --file "$tmp/matrix.html" --virtual-time-budget=0 > "$tmp/result"
grep -x '2450 CSS numeric types matched' "$tmp/result"
