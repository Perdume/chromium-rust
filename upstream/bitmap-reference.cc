// Supply narrow adapters for the original Blink geometry functions.
#include <algorithm>
#include <climits>
#include <cmath>
#include <cstdio>
#include <random>
namespace base {
int ClampAdd(int x, int y) { return std::clamp<long long>(1LL*x+y, INT_MIN, INT_MAX); }
int ClampSub(int x, int y) { return std::clamp<long long>(1LL*x-y, INT_MIN, INT_MAX); }
}
template<typename T> T ClampTo(double n) {
  return static_cast<T>(std::clamp(n, 0., double(UINT_MAX)));
}
namespace gfx {
struct Rect {
  int x, y, w, h;
  int width() const { return w; }
  int height() const { return h; }
};
struct Size { int w, h; };
}
struct ImageBitmapOptions {
  unsigned w, h;
  bool hasResizeWidth() const { return w != 0; }
  bool hasResizeHeight() const { return h != 0; }
  unsigned resizeWidth() const { return w; }
  unsigned resizeHeight() const { return h; }
};
#include "bitmap.inc"

int main() {
  std::mt19937 rng(44);
  for (int i=0; i<100000; ++i) {
    int x=int(rng()), y=int(rng());
    int w=1+int(rng()%8192), h=1+int(rng()%8192);
    if (i&4) w=-w;
    if (i&8) h=-h;
    if (i%101==0) x=INT_MIN;
    if (i%103==0) y=INT_MIN;
    ImageBitmapOptions options{(i&1)?unsigned(rng()%8192+1):0,
                               (i&2)?unsigned(rng()%8192+1):0};
    auto rect=NormalizedCropRect(x,y,w,h);
    auto size=ParseDstSize(&options,rect);
    std::printf("%d %d %d %d %u %u %d %d %d %d %d %d\n", x,y,w,h,options.w,options.h,
                rect.x,rect.y,rect.w,rect.h,size.w,size.h);
  }
}
