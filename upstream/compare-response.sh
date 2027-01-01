#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/fetch/response.cc"
sed -n '/^bool IsNullBodyStatus(/,/^}/p; /^bool IsValidReasonPhrase(/,/^}/p' "$src" >"$tmp/response.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/response-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_RESPONSE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    fetch::response::blink_response_status -- --exact --ignored --nocapture
