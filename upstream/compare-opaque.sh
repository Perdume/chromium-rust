#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/services/network/cors/cors_url_loader.cc"
sed -n '/^mojom::FetchResponseType CalculateResponseTainting(/,/^}/p; /^void CorsURLLoader::CheckTainted(/,/^}/p' "$src" >"$tmp/opaque.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/opaque-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_OPAQUE="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::cors::opaque::tests::chromium_opaque -- --exact --ignored --nocapture
