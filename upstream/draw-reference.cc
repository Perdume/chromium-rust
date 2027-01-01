// Adapters for the original Blink and gfx functions extracted by compare-draw.sh.
#include <algorithm>
#include <cstdio>
#include <limits>
#include <random>

namespace gfx {
struct SizeF {
#include "size.inc"
  float w, h;
  SizeF(float x, float y) : w(clamp(x)), h(clamp(y)) {}
  float width() const { return w; }
  float height() const { return h; }
};
struct Vector2dF { float x, y; };
struct PointF {
  float x, y;
  void Scale(float a, float b) { x *= a; y *= b; }
  Vector2dF operator-(PointF p) const { return {x - p.x, y - p.y}; }
};
struct RectF {
  PointF p;
  SizeF s;
  RectF(float x, float y, float w, float h) : p{x,y}, s(w,h) {}
  float x() const { return p.x; }
  float y() const { return p.y; }
  float right() const { return x() + s.w; }
  float bottom() const { return y() + s.h; }
  SizeF size() const { return s; }
  PointF origin() const { return p; }
  bool IsEmpty() const { return !s.w || !s.h; }
  void Scale(float a, float b) { p.Scale(a,b); s = SizeF(s.w*a,s.h*b); }
  void Offset(Vector2dF d) { p.x += d.x; p.y += d.y; }
  void SetRect(float x, float y, float w, float h) { *this = RectF(x,y,w,h); }
  bool Contains(const RectF& rect) const;
  void Intersect(const RectF& rect);
};
#include "geometry.inc"
}
struct CanvasRenderingContext {
  template<typename T> static void AdjustRectForCanvas(T&, T&, T&, T&);
};
#include "draw.inc"

gfx::RectF normalized(const float* values) {
  double x=values[0], y=values[1], w=values[2], h=values[3];
  CanvasRenderingContext::AdjustRectForCanvas(x,y,w,h);
  return gfx::RectF(x,y,w,h);
}
int main() {
  std::mt19937 rng(45);
  for (int i=0; i<100000; ++i) {
    float v[18] = {};
    v[0] = 1+rng()%8192;
    v[1] = 1+rng()%8192;
    for (int j=2; j<10; ++j)
      v[j] = (int(rng()%20001)-5000) / 10000.f * v[j%2];
    if (i&1) v[4] *= -1;
    if (i&2) v[5] *= -1;
    if (i&4) v[8] *= -1;
    if (i&8) v[9] *= -1;
    if (i%67==0) v[4]=0;
    if (i%97==0) v[5]=1e-7f;
    auto src=normalized(v+2), dst=normalized(v+6);
    if (!src.IsEmpty() && !dst.IsEmpty()) {
      ClipRectsToImageRect(gfx::RectF(0,0,v[0],v[1]), &src, &dst);
      if (!src.IsEmpty() && !dst.IsEmpty()) {
        v[10]=src.x(); v[11]=src.y(); v[12]=src.s.w; v[13]=src.s.h;
        v[14]=dst.x(); v[15]=dst.y(); v[16]=dst.s.w; v[17]=dst.s.h;
      }
    }
    if (std::fwrite(v,sizeof(v),1,stdout)!=1) return 1;
  }
}
