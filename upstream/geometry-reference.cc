// Verification harness only. compare-geometry.sh supplies the Blink methods.
#include <algorithm>
#include <cassert>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#define DCHECK(x) assert(x)
#define DCHECK_LE(x, y) assert((x) <= (y))
#define DCHECK_GT(x, y) assert((x) > (y))

namespace gfx {
struct SizeF {
  float x, y;
  float width() const { return x; }
  float height() const { return y; }
  void Scale(float k) { x *= k; y *= k; }
  void set_width(float v) { x = std::max(0.f, v); }
  void set_height(float v) { y = std::max(0.f, v); }
};
struct OutsetsF {
  float l, t, r, b;
  float left() const { return l; }
  float top() const { return t; }
  float right() const { return r; }
  float bottom() const { return b; }
};
}

struct FloatRoundedRect {
  struct Radii {
    gfx::SizeF top_left_, top_right_, bottom_left_, bottom_right_;
    gfx::SizeF TopLeft() const { return top_left_; }
    gfx::SizeF TopRight() const { return top_right_; }
    gfx::SizeF BottomLeft() const { return bottom_left_; }
    gfx::SizeF BottomRight() const { return bottom_right_; }
    void Scale(float);
    void Outset(const gfx::OutsetsF&);
  };
  gfx::SizeF rect_;
  Radii radii_;
  void ConstrainRadii();
  bool IsRenderable() const;
};

enum AspectRatioFit { kAspectRatioFitGrow, kAspectRatioFitShrink };
struct LayoutUnit {
  int32_t raw;
  operator int32_t() const { return raw; }
  LayoutUnit MulDiv(LayoutUnit m, LayoutUnit d) const {
    int64_t q = int64_t(raw) * m.raw / d.raw;
    return {int32_t(std::clamp<int64_t>(q, INT32_MIN, INT32_MAX))};
  }
};
struct PhysicalSize {
  LayoutUnit width, height;
  PhysicalSize FitToAspectRatio(const PhysicalSize&, AspectRatioFit) const;
};
#include "methods.inc"

int main() {
  uint32_t state = 0x893bd52u;
  auto next = [&]() { return state = 1664525u * state + 1013904223u; };
  auto px = [&]() { return float((next() >> 9) % 131073) / 64; };
  auto radius = [&]() { return (next() >> 29) ? px() : 0.f; };
  auto unit = [&]() { return LayoutUnit{int32_t(1 + next() % 4000000)}; };
  auto write = [](auto n) {
    static_assert(sizeof(n) == 4);
    if (fwrite(&n, sizeof(n), 1, stdout) != 1) std::abort();
  };
  for (int i = 0; i < 100000; ++i) {
    FloatRoundedRect box{{px(),px()},{}};
    write(box.rect_.x); write(box.rect_.y);
    auto& r = box.radii_;
    auto corners = {&r.top_left_, &r.top_right_, &r.bottom_left_, &r.bottom_right_};
    for (auto* c : corners) {
      *c = {radius(),radius()};
      write(c->x); write(c->y);
    }
    box.ConstrainRadii();
    for (auto* c : corners) { write(c->x); write(c->y); }
    gfx::OutsetsF edges{px()/8-128,px()/8-128,px()/8-128,px()/8-128};
    write(edges.l); write(edges.t); write(edges.r); write(edges.b);
    r.Outset(edges);
    for (auto* c : corners) { write(c->x); write(c->y); }
    PhysicalSize bounds{unit(),unit()}, ratio{unit(),unit()};
    write(bounds.width.raw); write(bounds.height.raw);
    write(ratio.width.raw); write(ratio.height.raw);
    for (auto fit : {kAspectRatioFitShrink, kAspectRatioFitGrow}) {
      auto result = bounds.FitToAspectRatio(ratio, fit);
      write(result.width.raw); write(result.height.raw);
    }
  }
}
