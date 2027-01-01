#!/bin/sh
# Extract the HTTP path only. No file URL is passed to the network provider.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^bool CSSStyleSheetResource::CanUseSheet(/,/^}/{
    /^  KURL sheet_url =/,/^  }/d
    p
}' "$ref/third_party/blink/renderer/core/loader/resource/css_style_sheet_resource.cc" >"$tmp/decision.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/stylesheets-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_STYLESHEET_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::sheets::tests::blink_sheet_mime -- --exact --ignored --nocapture
