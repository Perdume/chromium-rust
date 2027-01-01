#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
platform="$ref/third_party/blink/renderer/platform"
sed -n '/^bool HttpUtil::IsTokenChar(/,/^}/p' "$ref/net/http/http_util.cc" >"$tmp/token.inc"
sed -n '/^bool IsValidHTTPHeaderValue(/,/^}/p; /^bool IsValidHTTPToken(/,/^}/p' "$platform/network/http_parsers.cc" >"$tmp/blink.inc"
sed -n '/^bool IsHTTPWhitespace(/,/^}/p; /^String FetchUtils::NormalizeHeaderValue(/,/^}/p' "$platform/loader/fetch/fetch_utils.cc" >>"$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/headers-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_HEADERS_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    fetch::headers::blink_header_bytes -- --exact --ignored --nocapture
