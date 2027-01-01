#!/bin/sh
# Blink style and layout invalidation on a sequence of font change notifications.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^void StyleEngine::InvalidateStyleAndLayoutForFontUpdates()/,/^}/p
        /^void StyleEngine::MarkFontsNeedUpdate()/,/^}/p' \
    "$ref/third_party/blink/renderer/core/css/style_engine.cc" >"$tmp/methods.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/font-invalidation-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_INVALIDATION_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    script::fonts::tests::font_invalidations -- --exact --ignored --nocapture
