// The harness supplies nullable ASCII string operations. The conversion
// and credential-mode switch below come from the pinned Blink sources.
#include <cstdlib>
#include <iostream>
#include <string>
#define NOTREACHED() std::abort()
struct String {
  std::string value;
  bool missing = false;
  bool IsNull() const { return missing; }
};
bool EqualIgnoringAsciiCase(String s, const char* lower) {
  for (auto& c : s.value)
    if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
  return s.value == lower;
}
#include "attribute.inc"
namespace network::mojom {
enum class CredentialsMode { kSameOrigin, kInclude };
}
using network::mojom::CredentialsMode;
struct ScriptLoader {
  static CredentialsMode ModuleScriptCredentialsMode(CrossOriginAttributeValue);
};
#include "credentials.inc"
void emit(String s) {
  auto attr = GetCrossOriginAttributeValue(s);
  auto mode = ScriptLoader::ModuleScriptCredentialsMode(attr);
  std::cout << (mode == CredentialsMode::kInclude) << '|' << (s.IsNull() ? "-" : s.value) << '\n';
}
int main() {
  emit({"", true});
  for (auto s : {"", "anonymous", "include", "same-origin", "use-credentials ",
                 " use-credentials", "usecredentials", "use_credentials"})
    emit({s});
  for (int mask = 0; mask < (1 << 14); ++mask) {
    std::string s = "use-credentials";
    int bit = 1;
    for (char& c : s) {
      if (c == '-') continue;
      if (mask & bit) c -= 'a' - 'A';
      bit <<= 1;
    }
    emit({s});
  }
}
