// UTF-16 adapters for Blink's identifier serializer. The Rust build does
// not include this program or require ICU.
#include <cstdint>
#include <cstdio>
#include <string>

using UChar32 = uint32_t;
unsigned U16_LENGTH(UChar32 c) { return c > 0xffff ? 2 : 1; }
struct String : std::u16string {
  UChar32 CodePointAtOrZero(unsigned i) const {
    auto c = at(i);
    if (c < 0xd800 || c > 0xdfff) return c;
    if (c >= 0xdc00 || i + 1 == size()) return 0;
    auto d = at(i + 1);
    if (d < 0xdc00 || d > 0xdfff) return 0;
    return 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00);
  }
};
struct StringBuilder : std::u16string {
  void Append(UChar32 c) {
    if (c <= 65535) {
      push_back(c);
    } else {
      push_back(0xd800 + ((c - 65536) >> 10));
      push_back(0xdc00 + (c & 1023));
    }
  }
};
void FormatTo(StringBuilder& s, const char*, UChar32 c) {
  char ascii[16];
  std::snprintf(ascii, sizeof ascii, "\\%x ", c);
  for (auto p = ascii; *p; ++p) s.Append(*p);
}
#include "escape.inc"

void emit(const String& s) {
  StringBuilder out;
  SerializeIdentifier(s, out, false);
  for (auto c : out) {
    std::putchar(c & 255);
    std::putchar(c >> 8);
  }
}
int main() {
  String s;
  for (unsigned c = 0; c <= 65535; ++c) s.push_back(c);
  emit(s);
  for (unsigned c = 0; c < 128; ++c) {
    s.assign(1, c);
    emit(s);
    s.insert(s.begin(), '-');
    emit(s);
  }
  s.clear();
  for (unsigned c = 0xd800; c < 0xdc00; ++c) {
    s.push_back(c);
    s.push_back(c + 1024);
  }
  emit(s);
}
