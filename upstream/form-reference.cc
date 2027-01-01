// Standalone adapter for the four functions extracted by compare-form.sh.
// Only URLSearchParams' kDoNotNormalizeCRLF mode is used here.
#include <cassert>
#include <codecvt>
#include <cstdlib>
#include <iostream>
#include <locale>
#include <string>
#include <string_view>
#include <vector>

template <typename T> struct Vector : std::vector<T> {
  template <typename Range> void append_range(const Range& range) {
    this->insert(this->end(), std::begin(range), std::end(range));
  }
};

namespace base {
constexpr std::string_view span_from_cstring(const char* input) {
  return input;
}
}  // namespace base
#define DCHECK_EQ(x, y) assert((x) == (y))
bool IsAsciiAlphanumeric(unsigned char c) {
  return ('a' <= c && c <= 'z') || ('A' <= c && c <= 'Z') ||
         ('0' <= c && c <= '9');
}
void AppendNormalized(Vector<char>&, const std::string&) { std::abort(); }
struct EncodedFormData {
  enum EncodingType { kTextPlain, kFormUrlEncoded };
};
struct FormDataEncoder {
  enum Mode { kNormalizeCRLF, kDoNotNormalizeCRLF };
  static void EncodeStringAsFormData(Vector<char>&, const std::string&, Mode);
  static void AddKeyValuePairAsFormData(Vector<char>&, const std::string&,
                                        const std::string&,
                                        EncodedFormData::EncodingType, Mode);
};
#include "form.inc"

int main() {
  std::wstring_convert<std::codecvt_utf8<char32_t>, char32_t> utf8;
  Vector<char> row;
  for (char32_t c = 0; c <= 0x10ffff; ++c) {
    if (c >= 0xd800 && c <= 0xdfff) continue;
    const auto bytes = utf8.to_bytes(c);
    FormDataEncoder::AddKeyValuePairAsFormData(
        row, bytes, bytes, EncodedFormData::kFormUrlEncoded,
        FormDataEncoder::kDoNotNormalizeCRLF);
    if ((c & 255) == 255) {
      std::cout.write(row.data(), row.size()) << '\n';
      row.clear();
    }
  }
  return !std::cout.good();
}
