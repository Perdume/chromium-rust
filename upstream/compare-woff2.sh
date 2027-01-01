#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
w="$ref/third_party/woff2"
css="$ref/third_party/blink/web_tests/external/wpt/css"
c++ -std=c++20 -O2 -I"$w/include" -I"$w/src" "$here/woff2-reference.cc" \
    "$w/src/table_tags.cc" "$w/src/variable_length.cc" "$w/src/woff2_common.cc" \
    "$w/src/woff2_out.cc" -lbrotlidec -o "$tmp/reference"
cd "$here/.."
"$tmp/reference" script/tests/woff2/*.woff2 script/tests/collections/*.woff2 \
    "$css/css-font-loading/resources/GenI102.woff2" \
    "$css/css-font-loading/resources/GenR102.woff2" \
    "$css/css-fonts/resources/NotoSansMongolian-18xx.woff2" >"$tmp/vectors"
WOFF2_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::woff2::tests::reference -- --exact --ignored --nocapture
