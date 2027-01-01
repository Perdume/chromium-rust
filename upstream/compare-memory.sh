#!/bin/sh
# Build only the isolated V8 decisions, never link them into the browser.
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
# Extract the length checks after numeric conversion. The adapter provides
# the declared maximum and returns false in place of constructing an error.
sed -n '/^constexpr size_t kWasmPageSize = /p' "$ref/v8/src/wasm/wasm-constants.h" >"$tmp/page.inc"
sed -n '
/^  if (new_byte_length > array_buffer->max_byte_length()) {/p
/^    if (new_byte_length < old_byte_length ||$/,/kWasmPageSize) != 0) {/p
' "$ref/v8/src/builtins/builtins-arraybuffer.cc" >"$tmp/resize.inc"
test "$(wc -l < "$tmp/resize.inc")" -eq 3
sed -i 's/ {$/ return false;/' "$tmp/resize.inc"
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
namespace wasm {
#include "page.inc"
}
struct Limit {
  size_t max;
  size_t max_byte_length() const { return max; }
};
bool valid(size_t old_byte_length, Limit* array_buffer, size_t new_byte_length) {
#include "resize.inc"
  return true;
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
  const size_t page = wasm::kWasmPageSize;
  for (size_t max = 0; max <= 4 * page; max += page) {
    Limit limit{max};
    for (size_t old = 0; old <= max; old += page) {
      auto write = [&](size_t n){
        std::cout << old << ' ' << max << ' ' << n << ' '
                  << valid(old, &limit, n) << '\n';
      };
      for (size_t n = 0; n <= 6 * page; n += page) {
        write(n == 0 ? 0 : n - 1);
        write(n);
        write(n + 1);
      }
      for (int i = 0; i < 32; i++) write(random() % (6 * page));
    }
  }
}
CPP
c++ -std=c++20 -O2 -I"$tmp" "$tmp/reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
V8_MEMORY_INPUT="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    wasm_memory::v8_page_conversion -- --exact --ignored --nocapture
