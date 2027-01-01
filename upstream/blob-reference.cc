// Standalone adapter for Blink's blob.cc. Only the extracted methods
// decide which characters and ranges are valid.
#include <cassert>
#include <cstdint>
#include <iostream>
#include <limits>
#include <random>
#include <string>
#define DCHECK_NE(a, b) assert((a) != (b))
using UChar = char16_t;
struct String : std::u16string {
  using std::u16string::u16string;
  bool IsNull() const { return false; }
  String ToAsciiLower() const {
    String result = *this;
    for (auto& c : result)
      if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
    return result;
  }
};
const String g_empty_string;
struct Blob {
  static String NormalizeType(const String&);
  static void ClampSliceOffsets(uint64_t, int64_t&, int64_t&);
};
#include "blob.inc"

int main() {
  for (int code = 0; code <= 65535; ++code) {
    const auto s = Blob::NormalizeType(String(1, code));
    std::cout << (s.empty() ? -1 : static_cast<int>(s.front())) << '\n';
  }
  for (int n : {65535, 65536})
    std::cout << Blob::NormalizeType(String(n, 'T')).size() << '\n';

  std::mt19937_64 random(156);
  for (int i = 0; i < 100000; ++i) {
    const uint64_t size = i % 23 ? random() % 100000 : 0;
    auto index = [&]() -> int64_t {
      switch (random() % 12) {
        case 0: return INT64_MIN;
        case 1: return INT64_MAX;
        case 2: return size;
        case 3: return -static_cast<int64_t>(size);
        default: return static_cast<int64_t>(random() % 200001) - 100000;
      }
    };
    int64_t start = index(), end = index();
    std::cout << size << ' ' << start << ' ' << end << ' ';
    Blob::ClampSliceOffsets(size, start, end);
    std::cout << start << ' ' << end << '\n';
  }
  return !std::cout.good();
}
