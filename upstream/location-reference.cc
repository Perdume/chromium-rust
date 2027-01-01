// Parsed Location fields only. Feed Chromium's response code, duplicate
// field and redirect logic without a socket or HTTP framing layer.
#include <array>
#include <cctype>
#include <cstdint>
#include <iostream>
#include <optional>
#include <string>
#include <vector>
namespace base {
bool IsHexDigit(char c) { return std::isxdigit(static_cast<unsigned char>(c)); }
void AppendHexEncodedByte(unsigned char c, std::string& out) {
  const char* hex = "0123456789ABCDEF";
  out.push_back(hex[c >> 4]);
  out.push_back(hex[c & 15]);
}
#include "escape.inc"
}
enum {
#define HTTP_STATUS_ENUM_VALUE(name, code, text) HTTP_##name = code,
#include "net/http/http_status_code_list.h"
#undef HTTP_STATUS_ENUM_VALUE
};
struct HttpResponseHeaders {
  int response_code_;
  struct Field { size_t value_begin; size_t value_end; std::string text; };
  std::vector<Field> parsed_;
  size_t FindHeader(size_t i, std::string_view) const {
    return i < parsed_.size() ? i : std::string::npos;
  }
  std::string_view header_value(const Field& field) const { return field.text; }
  std::optional<std::string_view> EnumerateHeader(size_t* i, std::string_view) const {
    if (*i >= parsed_.size()) return std::nullopt;
    return header_value(parsed_[(*i)++]);
  }
  static bool IsRedirectResponseCode(int);
  bool IsRedirect(std::string*) const;
};
struct HttpUtil {
  static bool HeadersContainMultipleCopiesOfField(const HttpResponseHeaders&, const std::string&);
};
#include "headers.inc"
void emit(int code, int index, const std::vector<std::string>& fields) {
  HttpResponseHeaders h{code};
  for (const auto& item : fields) h.parsed_.push_back({0, item.size(), item});
  std::string location;
  std::cout << code << ' ' << index << ' ';
  if (HttpUtil::HeadersContainMultipleCopiesOfField(h, "Location")) std::cout << "error";
  else if (h.IsRedirect(&location)) std::cout << location;
  else std::cout << "none";
  std::cout << '\n';
}
int main() {
  std::vector<std::vector<std::string>> cases = {
    {}, {""}, {"/x"}, {"/x", "/x"}, {"/x", "/y"}, {"", "/y"}, {"../a,b%2F#x"}
  };
  for (int code = 100; code < 600; ++code)
    for (int i = 0; i < int(cases.size()); ++i) emit(code, i, cases[i]);
  for (int i = 128; i < 256; ++i) emit(302, i, {std::string("/") + char(i)});
}
