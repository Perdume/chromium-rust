#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/base/strings/string_number_conversions_internal.h"
sed -n '/^template <int BASE, typename CHAR>$/,/^bool StringToIntImpl(/p; /^bool StringToIntImpl(/,/^}/ { /^bool StringToIntImpl(/!p; }' "$src" >"$tmp/number.inc"
sed -n '/^bool StringToInt64(std::string_view input,/,/^}/p' \
  "$ref/base/strings/string_number_conversions.cc" >"$tmp/int64.inc"
src="$ref/services/network/cors/preflight_result.cc"
sed -n '/^constexpr base::TimeDelta kDefaultTimeout/p; /^constexpr base::TimeDelta kMaxTimeout/p; /^base::TimeDelta ParseAccessControlMaxAge(/,/^}/p' "$src" >"$tmp/age.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/preflight-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_PREFLIGHT="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::cors::cache::tests::chromium_max_age -- --exact --ignored --nocapture
