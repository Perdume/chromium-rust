// Test adapter for Blink's Encode16BitString. The extracted method decides
// when to join, replace or save a surrogate. Use libc for scalar encoding.
#include <cassert>
#include <climits>
#include <clocale>
#include <cuchar>
#include <iostream>
#include <optional>
#include <random>
#include <span>
#include <string>
#include <utility>

#define DCHECK(x) assert(x)
#define DCHECK_NE(a, b) assert((a) != (b))
namespace base { using std::span; }
using UChar = char16_t;
struct String {
  std::u16string units;
  std::span<const UChar> Span16() const { return units; }
};
enum class UnencodableHandling { kNone, kXmlCharRef };
struct Codec {
  std::string Encode(std::span<const UChar> s, UnencodableHandling) {
    std::string result;
    std::mbstate_t state{};
    for (size_t i = 0; i < s.size(); i++) {
      char32_t c = s[i];
      if (c >= 0xd800 && c <= 0xdfff) {
        if (c <= 0xdbff && i+1 < s.size() && s[i+1] >= 0xdc00 && s[i+1] <= 0xdfff)
          c = 0x10000 + ((c - 0xd800) << 10) + s[++i] - 0xdc00;
        else
          c = 0xfffd;
      }
      char bytes[MB_LEN_MAX];
      auto n = std::c32rtomb(bytes, c, &state);
      assert(n <= MB_LEN_MAX);
      result.append(bytes, n);
    }
    return result;
  }
};
struct Transformer {
  std::optional<UChar> pending_high_surrogate_;
  Codec codec;
  Codec* encoder_ = &codec;
  static std::string ReplacementCharacterInUtf8() { return "\ufffd"; }
#include "encoder.inc"
  void check(const String& input) {
    auto previous = std::exchange(pending_high_surrogate_, std::nullopt);
    std::string prefix, result;
    bool have_output = Encode16BitString(input, previous, &prefix, &result);
    assert(have_output == !(prefix + result).empty());
    std::cout << unsigned(previous.value_or(0)) << ' ' << input.units.size();
    for (auto u : input.units) std::cout << ' ' << unsigned(u);
    std::cout << ' ' << unsigned(pending_high_surrogate_.value_or(0));
    for (unsigned char b : prefix + result) std::cout << ' ' << unsigned(b);
    std::cout << '\n';
  }
};
int main() {
  assert(std::setlocale(LC_CTYPE, "C.UTF-8"));
  Transformer t;
  for (unsigned i = 0; i <= 65535; ++i) {
    for (unsigned previous : {0u, 0xd800u, 0xdbffu}) {
      t.pending_high_surrogate_.reset();
      if (previous) t.pending_high_surrogate_ = previous;
      t.check({std::u16string(1, UChar(i))});
    }
  }
  std::mt19937 random(24);
  for (unsigned i = 0; i < 20000; i++) {
    String input;
    input.units.resize(1 + random() % 16);
    for (auto& u : input.units)
      u = random() % 2 ? random() % 65536 : 0xd800 + random() % 2048;
    t.check(input);
  }
}
