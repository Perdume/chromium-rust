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
constexpr uint64_t Uint128Low64(uint128 x) { return uint64_t(x); }
constexpr uint64_t Uint128High64(uint128 x) { return uint64_t(x >> 64); }
}
CPP
# The hash check above pins these ranges. Keep the parser classes and
# conversion algorithms, removing the constructors and paths for GC handles.
v="$ref/v8/src"
{
    sed -n '/^int32_t DoubleToInt32(double x) {/,/^}/p' "$v/numbers/conversions-inl.h"
    sed -n '340,494p;500,505p;516,533p;556,567p;569,579p' "$v/numbers/conversions.cc"
    cat <<'CPP'
void StringToIntHelper::ParseInt() {
  if (raw_one_byte_subject_) {
    DetectRadixInternal(raw_one_byte_subject_, length_);
    if (state_ == State::kRunning) ParseOneByte(raw_one_byte_subject_);
  } else {
    DetectRadixInternal(raw_two_byte_subject_, length_);
    if (state_ == State::kRunning) ParseTwoByte(raw_two_byte_subject_);
  }
}
CPP
    sed -n '596,679p;683,951p' "$v/numbers/conversions.cc"
} >"$tmp/v8-methods.inc"
base="$v/base/numbers"
c++ -std=c++20 -DNDEBUG -O2 -ffp-contract=off -ffunction-sections -fdata-sections \
    -Wl,--gc-sections -I"$ref/v8" -I"$tmp" -I"$ref/third_party/fast_float/src/include" \
    "$here/numbers-reference.cc" "$base/strtod.cc" "$base/bignum.cc" \
    "$base/cached-powers.cc" "$base/diy-fp.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/numbers"
cd "$here/.."
V8_NUMBER_VECTORS="$tmp/numbers" cargo test --locked --manifest-path script/Cargo.toml \
    numbers::tests::v8_differential -- --exact --ignored --nocapture
