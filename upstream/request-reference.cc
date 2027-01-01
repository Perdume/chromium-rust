// Isolated Blink method normalization and network CORS predicates. Only
// ASCII comparison helpers and method-name constants are supplied here.
#include <cstdint>
#include <iostream>
#include <string>
#include <string_view>

using AtomicString = std::string;
namespace http_names {
const AtomicString kGET="GET", kPOST="POST", kDELETE="DELETE",
                   kHEAD="HEAD", kOPTIONS="OPTIONS", kPUT="PUT";
}
namespace net::HttpRequestHeaders {
constexpr auto kGetMethod="GET", kHeadMethod="HEAD", kPostMethod="POST",
               kConnectMethod="CONNECT", kTraceMethod="TRACE", kTrackMethod="TRACK";
}
namespace base {
std::string ToUpperASCII(std::string_view text) {
  std::string result(text);
  for (char& c : result) if (c >= 'a' && c <= 'z') c -= 'a' - 'A';
  return result;
}
}
bool EqualIgnoringAsciiCase(const AtomicString& a, const AtomicString& b) {
  return base::ToUpperASCII(a) == base::ToUpperASCII(b);
}
struct FetchUtils { static AtomicString NormalizeMethod(const AtomicString&); };
#include "method.inc"
#include "cors.inc"

int main() {
  for (unsigned b = 0; b <= 255; ++b)
    std::cout << IsCorsUnsafeRequestHeaderByte(char(b)) << '\n';
  for (std::string name : {"GET", "POST", "DELETE", "HEAD", "PUT", "OPTIONS",
                           "TRACE", "TRACK", "CONNECT", "PATCH", "PROPFIND", "PROPPATCH", "UNLOCK", "CUSTOM"}) {
    for (unsigned mask = 0; mask < (1u << name.size()); ++mask) {
      auto variant = name;
      for (unsigned i = 0; i < name.size(); ++i)
        if (mask & (1u << i)) variant[i] += 'a' - 'A';
      std::cout << variant << ' ' << FetchUtils::NormalizeMethod(variant)
                << ' ' << IsForbiddenMethod(variant)
                << ' ' << IsCorsSafelistedMethod(variant) << '\n';
    }
  }
}
