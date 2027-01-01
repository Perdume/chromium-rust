#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/platform/loader/fetch/fetch_utils.cc"
sed -n '/^AtomicString FetchUtils::NormalizeMethod(/,/^}/p' "$src" >"$tmp/method.inc"
src="$ref/services/network/public/cpp/cors/cors.cc"
sed -n '/^bool IsCorsUnsafeRequestHeaderByte(/,/^}/p; /^bool IsForbiddenMethod(/,/^}/p; /^bool IsCorsSafelistedMethod(/,/^}/p' "$src" >"$tmp/cors.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/request-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_REQUEST_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    fetch::policy::blink_request_checks -- --exact --ignored --nocapture
