// Provide the subset of WTF string operations used by Blink for Latin-1 input.
// Validation and the whitespace predicate come from the pinned sources.
#include <array>
#include <cstdint>
#include <iostream>
#include <string>
#include <string_view>

using UChar = char16_t;
using StringView = std::u16string_view;
#define UNSAFE_BUFFERS(x) (x)
namespace net {
struct HttpUtil { static bool IsTokenChar(char); };
#include "token.inc"
}

struct String : std::u16string {
  using std::u16string::u16string;
  bool ContainsOnlyLatin1OrEmpty() const {
    for (auto ch : *this) if (ch > 255) return false;
    return true;
  }
  bool contains(char ch) const { return find(ch) != npos; }
  String StripWhiteSpace(bool (*test)(UChar)) const {
    auto first = begin(), last = end();
    while (first != last && test(*first)) ++first;
    while (first != last && test(last[-1])) --last;
    return String(first, last);
  }
};
struct FetchUtils { static String NormalizeHeaderValue(const String&); };
#include "blink.inc"

int main() {
  for (unsigned a = 0; a < 256; ++a) {
    for (unsigned b = 0; b < 256; ++b) {
      const String input{UChar(a), UChar(b)};
      const auto value = FetchUtils::NormalizeHeaderValue(input);
      std::cout.put(IsValidHTTPToken(input));
      if (!IsValidHTTPHeaderValue(value)) {
        std::cout.put(char(255));
        continue;
      }
      std::cout.put(char(value.size()));
      for (auto ch : value) std::cout.put(char(ch));
    }
  }
}
