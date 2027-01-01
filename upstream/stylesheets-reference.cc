// Stand-ins for the response, parser context and ASCII string primitives.
#include <cctype>
#include <cstdint>
#include <iostream>
#include <string>
using AtomicString = std::string;
struct CSSParserContext {};
enum class MIMETypeCheck { kStrict, kLax };
bool EqualIgnoringAsciiCase(std::string text, const std::string& other) {
  for (auto& c : text) c = std::tolower(static_cast<unsigned char>(c));
  return text == other;
}
struct CSSStyleSheetResource {
  bool error;
  std::string value;
  bool ErrorOccurred() const { return error; }
  AtomicString HttpContentType() const { return value; }
  bool CanUseSheet(const CSSParserContext*, MIMETypeCheck) const;
};
#include "decision.inc"
int main() {
  uint32_t seed = 156;
  for (auto name : {"text/css", "application/x-unknown-content-type", "",
                    "text/plain", "application/css", "text/cssx", "text/css; charset=utf-8", "text/html"}) {
    for (int i = 0; i < 256; ++i) {
      std::string value = name;
      for (auto& c : value) {
        seed = seed * 1664525u + 1013904223u;
        if (seed >> 31) c = std::toupper(static_cast<unsigned char>(c));
      }
      for (int flags = 0; flags < 4; ++flags) {
        CSSStyleSheetResource sheet{bool(flags & 1), value};
        auto check = flags & 2 ? MIMETypeCheck::kLax : MIMETypeCheck::kStrict;
        std::cout << flags << '\t' << sheet.CanUseSheet(nullptr, check) << '\t' << value << '\n';
      }
    }
  }
}
