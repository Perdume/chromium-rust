#!/bin/sh
# Build only the isolated Blink decisions, never link them into the browser.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Extract the post-ToNumber validation from EnforceUint32.
sed -n '/^  if (!std::isfinite(double_number)) {/,/^  return static_cast<uint32_t>(double_number);/p' \
    "$ref/v8/src/wasm/wasm-js.cc" >"$tmp/number.inc"
test "$(grep -c 'static_cast<uint32_t>(double_number)' "$tmp/number.inc")" = 1
cat > "$tmp/reference.cc" <<'CPP'
#include <bit>
#include <cmath>
#include <cstdint>
#include <iostream>
#include <limits>
#include <optional>
#include <random>
#include <string>
struct ErrorThrower { void TypeError(const char*, const char*) {} };
std::string ToString(std::string s) {return s;}
std::optional<uint32_t> check(double double_number) {
  std::string argument_name("initial");
  ErrorThrower errors;
  auto* thrower = &errors;
#include "number.inc"
}
void print(double n) {
  auto value = check(n);
  std::cout << std::bit_cast<uint64_t>(n) << ' '
            << (value ? int64_t(*value) : -1) << '\n';
}
int main() {
  for (double x : {0., -0., 1., 65536., 262144., 4294967295., 4294967296.,
                   std::numeric_limits<double>::quiet_NaN(),
                   std::numeric_limits<double>::infinity()}) {
    print(x);
    print(std::nextafter(x, -INFINITY));
    print(std::nextafter(x, INFINITY));
  }
  std::mt19937_64 random(25);
  for(int i = 0; i < 50000; i++) {
    print(std::bit_cast<double>(uint64_t(random())));
    print(double(random() & 0xffffffffu) + 0.75);
  }
}
CPP
c++ -std=c++20 -O2 -I"$tmp" "$tmp/reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
V8_MEMORY_INPUT="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    wasm_memory::v8_page_conversion -- --exact --ignored --nocapture
