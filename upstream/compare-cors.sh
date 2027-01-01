#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/services/network/public/cpp/cors/cors.cc"
sed -n '/^base::expected<void, CorsErrorStatus> CheckAccess(/,/^}/p' "$src" >"$tmp/access.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/cors-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_CORS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::cors::tests::chromium_cors -- --exact --ignored --nocapture
