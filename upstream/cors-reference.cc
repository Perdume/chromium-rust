// Compile Chromium's CheckAccess in isolation. Test only HTTP(S) decisions.
// GURL validity affects the diagnostics on an already-rejected origin only.
#include <iostream>
#include <optional>
#include <string>
namespace mojom {
enum class CredentialsMode { kOmit, kInclude };
enum class CorsError {
  kWildcardOriginNotAllowed, kMissingAllowOriginHeader,
  kMultipleAllowOriginValues, kAllowOriginMismatch,
  kInvalidAllowOriginValue, kInvalidAllowCredentials
};
}
struct CorsErrorStatus {
  CorsErrorStatus(mojom::CorsError, std::string = {}) {}
};
namespace base {
template<class T, class E> using expected = bool;
bool ok() { return true; }
bool unexpected(CorsErrorStatus) { return false; }
}
struct GURL {
  explicit GURL(std::string) {}
  bool SchemeIsHTTPOrHTTPS() const { return true; }
  bool is_valid() const { return true; }
};
namespace url {
struct Origin {
  std::string value;
  std::string Serialize() const { return value; }
};
}
constexpr auto kAsterisk = "*";
constexpr auto kLowerCaseTrue = "true";
#include "access.inc"
int main() {
  using Field = std::optional<std::string>;
  for (std::string doc : {"http://localhost:3333", "https://a.test", "https://[::1]:9999"}) {
    for (Field origin : {Field{}, Field{""}, Field{"*"}, Field{doc}, Field{doc+"/"},
                         Field{"null"}, Field{"*, *"}, Field{doc+", "+doc},
                         Field{"https://other.test"}, Field{" " + doc}}) {
      for (Field creds : {Field{}, Field{""}, Field{"true"}, Field{"True"},
                           Field{"false"}, Field{"true, true"}}) {
        for (auto mode : {mojom::CredentialsMode::kInclude, mojom::CredentialsMode::kOmit}) {
          std::cout << doc << '\t' << origin.value_or("-") << '\t' << creds.value_or("-")
                    << '\t' << (mode == mojom::CredentialsMode::kInclude)
                    << '\t' << CheckAccess(GURL("https://other.test"),origin,creds,mode,{doc})
                    << '\n';
        }
      }
    }
  }
}
