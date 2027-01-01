// The cors and no-cors HTTP(S) paths, with a document initiator, no extension
// allowlist and no isolated worlds. Each digit denotes a distinct origin.
#include <iostream>
#include <optional>
#define DCHECK(x) ((void)0)
struct GURL {
  unsigned id;
  bool SchemeIs(const char*) const { return false; }
};
namespace mojom {
enum class FetchResponseType { kBasic, kCors, kOpaque };
enum class RequestMode { kNoCors, kCors, kNavigate };
}
namespace url {
constexpr auto kDataScheme = "data";
bool IsSameOriginWith(GURL a, GURL b) { return a.id == b.id; }
struct Origin {
  GURL value;
  bool IsSameOriginWith(GURL b) const { return url::IsSameOriginWith(value,b); }
};
}
struct OriginAccessList {
  enum class AccessState { kAllowed, kNotListed };
  AccessState CheckAccessState(url::Origin, GURL) const {
    return AccessState::kNotListed;
  }
};
namespace net {
struct RedirectInfo { GURL new_url; };
}
struct CorsURLLoader {
  struct {
    GURL url{0};
    mojom::RequestMode mode = mojom::RequestMode::kCors;
    std::optional<url::Origin> request_initiator{url::Origin{GURL{0}}};
  } request_;
  bool tainted_ = false;
  bool fetch_cors_flag_ = false;
  bool HasSpecialAccessToDestination() const { return false; }
  void SetCorsFlagIfNeeded();
  void CheckTainted(const net::RedirectInfo&);
};
namespace network { namespace mojom = ::mojom; }
namespace network::cors {
#include "should-check.inc"
}
#include "opaque.inc"
int main() {
  for (unsigned seq=0; seq<1024; ++seq) {
    CorsURLLoader loader;
    for (unsigned i=0; i<5; ++i) {
      GURL next{(seq >> (i*2)) & 3};
      if (i) loader.CheckTainted({next});
      loader.request_.url=next;
      loader.SetCorsFlagIfNeeded();
      const auto cors = CalculateResponseTainting(
          next,mojom::RequestMode::kCors,loader.request_.request_initiator,
          std::nullopt,loader.fetch_cors_flag_,loader.tainted_,{});
      const auto type=CalculateResponseTainting(
          next,mojom::RequestMode::kNoCors,loader.request_.request_initiator,
          std::nullopt,false,loader.tainted_,{});
      std::cout << next.id << loader.tainted_
                << (type==mojom::FetchResponseType::kOpaque)
                << (cors==mojom::FetchResponseType::kCors);
    }
    std::cout << '\n';
  }
}
