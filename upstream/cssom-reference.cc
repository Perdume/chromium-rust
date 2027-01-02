// Adapter for Blink's property spelling conversion. Stop at name lookup:
// exposure of properties depends on Blink runtime features and context.
#include <iostream>
#include <string>

using AtomicString = std::string;
using String = std::string;
using UChar = char;
struct ExecutionContext {};
struct CSSPropertyID {
  String key;
  static const CSSPropertyID kInvalid;
};
const CSSPropertyID CSSPropertyID::kInvalid{"!"};
struct StringBuilder {
  String buffer;
  void Append(char c) { buffer += c; }
  void ReserveCapacity(size_t len) { buffer.reserve(len); }
  String ReleaseString() { return buffer; }
};
bool IsAsciiUpper(char c) { return c >= 'A' && c <= 'Z'; }
char ToAsciiLower(char c) { return IsAsciiUpper(c) ? c + 32 : c; }
CSSPropertyID UnresolvedCSSPropertyID(const ExecutionContext*, String name) {
  return {name};
}

#include "blink.inc"

int main() {
  for (String s; std::getline(std::cin, s);)
    std::cout << s << '\t' << ParseCSSPropertyID(nullptr, s).key << '\n';
}
