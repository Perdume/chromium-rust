// Only used by compare-path.sh. Scalar adapters for SkVx and the subset
// of the path builder API needed to capture the original line and conic.
#include <array>
#include <cassert>
#include <cmath>
#include <cstdio>
#include <random>
#define SkASSERT(x) assert(x)
using SkScalar = float;
constexpr float SK_Scalar1 = 1, SK_ScalarHalf = .5f;
inline bool SkIsFinite(float x, float y) { return std::isfinite(x) && std::isfinite(y); }
inline double sk_ieee_double_divide(double x, double y) { return x/y; }
inline float sk_double_to_float(double x) { return float(x); }
inline float SkDoubleToScalar(double x) { return float(x); }
inline float SkScalarAbs(float x) { return std::abs(x); }
inline float SkScalarSqrt(float x) { return std::sqrt(x); }

namespace skvx {
struct double2 {
  double x, y;
  double operator[](int i) const { return i ? y : x; }
};
double dot(double2 u, double2 v) { return u.x*v.x + u.y*v.y; }
double cross(double2 u, double2 v) { return u.x*v.y - u.y*v.x; }
bool isfinite(double2 u) { return std::isfinite(u.x) && std::isfinite(u.y); }
double2 normalize(double2 v) {
  double n = std::sqrt(dot(v,v));
  return {v.x/n,v.y/n};
}
}
struct SkPoint {
  float fX, fY;
  static SkPoint Make(float x, float y) { return {x,y}; }
  void set(float x, float y) { fX=x; fY=y; }
  bool setLength(float);
  bool setLength(float,float,float);
  SkPoint operator+(SkPoint other) const { return {fX+other.fX,fY+other.fY}; }
};
using SkVector = SkPoint;
struct SkPathBuilder {
  std::array<SkPoint,1> fPts;
  float output[5] = {};
  void ensureMove() {}
  SkPathBuilder& lineTo(float x, float y) {
    output[0]=x; output[1]=y; return *this;
  }
  SkPathBuilder& lineTo(SkPoint p) { return lineTo(p.fX,p.fY); }
  SkPathBuilder& conicTo(SkPoint, SkPoint end, float weight) {
    output[2]=end.fX; output[3]=end.fY; output[4]=weight;
    return *this;
  }
  SkPathBuilder& arcTo(SkPoint, SkPoint, float);
};
#include "arc.inc"
int main() {
  std::mt19937 rng(5011);
  auto val = [&] { return (int(rng()%200001)-100000)/32.f; };
  for (int i=0; i<100000; ++i) {
    SkPoint a{val(), val()}, b{val(), val()}, c{val(), val()};
    float r = std::abs(val());
    switch (i%16) {
      case 0: a=b; break;
      case 1: c=b; break;
      case 2: c=a; break;
      case 3: r=0; break;
      case 4: a={0,0}; b={1,0}; c={2,val()*1e-7f}; break;
    }
    float input[] = {a.fX,a.fY,b.fX,b.fY,c.fX,c.fY,r};
    SkPathBuilder path;
    path.fPts[0]=a;
    path.arcTo(b,c,r);
    std::fwrite(input,sizeof(input),1,stdout);
    std::fwrite(path.output,sizeof(path.output),1,stdout);
  }
}
