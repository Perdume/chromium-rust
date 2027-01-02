// Test adapter for CustomElement::IsValidName with an empty embedder list.
#include <algorithm>
#include <cassert>
#include <iomanip>
#include <iostream>
#include <optional>
#include <set>
#include <span>
#include <string>

namespace base {
using std::span;
}
#define DCHECK assert
bool IsAsciiLower(char16_t c) { return 'a' <= c && c <= 'z'; }
bool IsAsciiUpper(char16_t c) { return 'A' <= c && c <= 'Z'; }
bool IsAsciiAlpha(char16_t c) { return IsAsciiLower(c) || IsAsciiUpper(c); }
bool IsAsciiDigit(char16_t c) { return '0' <= c && c <= '9'; }
bool IsAsciiSpaceWhatwg(char16_t c) {
  return c == ' ' || c == '\t' || c == '\n' || c == '\f' || c == '\r';
}

template <typename CharType>
#include "local.inc"

using Text = std::u16string;
constexpr auto kNotFound = Text::npos;
struct AtomicString : Text {
  explicit AtomicString(const Text& name) : Text(name) {}
  bool ContainsNoAsciiUpper() const {
    return std::none_of(begin(), end(), IsAsciiUpper);
  }
};
struct Document {
  static bool IsValidElementLocalName(const AtomicString& name) {
    return !name.empty() && !ParseElementLocalName<char16_t>(name);
  }
};
const std::set<Text> reserved = {
#include "reserved.inc"
};
struct CustomElement {
  struct EmptyNames {
    bool Contains(const AtomicString&) const { return false; }
  };
  static EmptyNames EmbedderCustomElementNames() { return {}; }
  static bool IsHyphenatedSpecElementName(const AtomicString& name) {
    return reserved.contains(name);
  }
#include "valid.inc"
};

int main() {
  std::set<Text> names = reserved;
  for (char16_t c = 0; c < 128; ++c) {
    names.insert(Text(u"x-") + c);
    names.insert(c + Text(u"-widget"));
    names.insert(Text(u"custom") + c + u"-box");
  }
  for (Text name : {u"", u"div", u"custom", u"-", u"abc-", u"abc--xyz",
                    u"foo-bar", u"foo-BAR", u"font-face-x", u"annotation-xml-x",
                    u"abc-\u0080", u"abc-\u00a0", u"abc-\u200d", u"abc-\ufeff",
                    u"abc-\uffff", u"abc-\u2028", u"abc-\U0001F680", u"x-요소",
                    u"요소-x", u"\u00e9-name", u"a-\u000btest", u"component-x:y"})
    names.insert(name);
  std::cout << R"(<body><script>
let count = 0;
function check(name, valid) {
  class Widget extends HTMLElement {}
  try {
    customElements.define(name, Widget);
    if (!valid || customElements.get(name) !== Widget) throw Error(name);
  } catch (e) {
    if (valid || e.name !== "SyntaxError") throw e;
  }
  ++count;
}
)";
  for (const auto& name : names) {
    std::cout << "check(\"" << std::hex << std::setfill('0');
    for (char16_t c : name)
      std::cout << "\\u" << std::setw(4) << static_cast<unsigned>(c);
    std::cout << "\"," << std::boolalpha
              << CustomElement::IsValidName(AtomicString(name), false) << ");\n";
  }
  std::cout << "document.title = count + ' custom element names matched';</script>\n";
}
