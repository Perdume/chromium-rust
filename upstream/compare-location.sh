#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n -e '/^struct Charmap {/,/^};/p' -e '/^std::string Escape(/,/^}/p' \
       -e '/^static const Charmap kNonASCIICharmap = /,/}};/p' \
       -e '/^std::string EscapeNonASCII(/,/^}/p' "$ref/base/strings/escape.cc" >"$tmp/escape.inc"
sed -n -e '/^bool HttpResponseHeaders::IsRedirectResponseCode(/,/^}/p' \
       -e '/^bool HttpResponseHeaders::IsRedirect(/,/^}/p' "$ref/net/http/http_response_headers.cc" >"$tmp/headers.inc"
sed -n '/^bool HttpUtil::HeadersContainMultipleCopiesOfField(/,/^}/p' "$ref/net/http/http_util.cc" >>"$tmp/headers.inc"
c++ -std=c++20 -O2 -I"$tmp" -I"$ref" "$here/location-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_LOCATION="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::redirect::tests::chromium_location -- --exact --ignored --nocapture
