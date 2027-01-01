#!/bin/sh
# Optional C++20 verification. The production browser does not link V8.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide the directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/absl/numeric"
cat >"$tmp/absl/numeric/int128.h" <<'CPP'
#pragma once
#include <cstdint>
namespace absl {
using uint128 = __uint128_t;
constexpr uint128 MakeUint128(uint64_t hi, uint64_t lo) { return (uint128(hi) << 64) | lo; }
constexpr uint64_t Uint128Low64(uint128 x) { return uint64_t(x); }
constexpr uint64_t Uint128High64(uint128 x) { return uint64_t(x >> 64); }
}
CPP
v="$ref/v8/src"
base="$v/base/numbers"
# Use the original digit writers, SimpleStringBuilder and all five views.
{
    grep -E '^constexpr int (kMaxFractionDigits|kDoubleToFixedMaxDigitsBeforePoint) =' "$v/numbers/conversions.h"
    sed -n '42,338p;1154,1535p' "$v/numbers/conversions.cc"
} >"$tmp/format.inc"
c++ -std=c++20 -DNDEBUG -O2 -ffp-contract=off -ffunction-sections -fdata-sections \
    -Wl,--gc-sections -I"$ref/v8" -I"$tmp" -I"$ref" \
    "$here/format-reference.cc" "$base/dtoa.cc" "$base/bignum.cc" \
    "$base/bignum-dtoa.cc" "$base/fixed-dtoa.cc" "$base/fast-dtoa.cc" \
    "$base/cached-powers.cc" "$base/diy-fp.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/format"
cd "$here/.."
V8_FORMAT_VECTORS="$tmp/format" cargo test --release --locked --manifest-path script/Cargo.toml \
    numbers::dtoa::tests::v8_format_differential -- --exact --ignored --nocapture
