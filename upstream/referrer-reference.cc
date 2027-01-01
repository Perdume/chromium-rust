// Exercise Chromium's policy decision with lengths of sanitized HTTP(S)
// URLs. URL parsing, userinfo and fragment removal are tested separately.
#include <cstdlib>
#include <iostream>
#include <utility>
#include "policy.inc"
#define NOTREACHED() std::abort()
struct GURL {
  int origin = 0;
  size_t length = 0;
  int shape = 0; // absent, origin, full
  GURL GetAsReferrer() const { return *this; }
  const GURL& spec() const { return *this; }
  size_t size() const { return length; }
  bool SchemeIsCryptographic() const { return origin >= 2; }
  GURL DeprecatedGetOriginAsURL() const { return {origin, 0, 1}; }
};
namespace url {
bool IsSameOriginWith(const GURL& a, const GURL& b) {
  return a.origin == b.origin;
}
}
struct URLRequestJob {
  static GURL ComputeReferrerForPolicy(ReferrerPolicy, const GURL&, const GURL&, bool*);
};
#include "referrer.inc"
int main() {
  for (int p = 0; p <= int(ReferrerPolicy::MAX); ++p)
    for (int a = 0; a < 4; ++a)
      for (int b = 0; b < 4; ++b)
        for (size_t length : {32, 4095, 4096, 4097, 5000}) {
          auto result = URLRequestJob::ComputeReferrerForPolicy(
              static_cast<ReferrerPolicy>(p), {a, length, 2}, {b, 32, 2}, nullptr);
          std::cout << p << ' ' << a << ' ' << b << ' ' << length
                    << ' ' << result.shape << '\n';
        }
}
