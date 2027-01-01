// Test-only type adapters. The extracted stages run one scalar lane, without
// FMA contraction. Return the selected stop index instead of fetching colors.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <random>
#include <vector>

struct Gradient {
  struct ColorStop { float stop; int index; };
  mutable std::vector<ColorStop> stops_;
  mutable bool stops_sorted_ = false;
  struct { void reset() {} } cached_shader_;
  void AddColorStop(const ColorStop&);
  void SortStopsIfNecessary() const;
};
#include "stops.inc"

using F = float;
using U32 = uint32_t;
using NoCtx = int;
using std::max, std::min;
float abs_(float x) { return std::abs(x); }
float sqrt_(float x) { return std::sqrt(x); }
template<class T> T if_then_else(bool b, T a, T c) { return b ? a : c; }
namespace SkRasterPipelineContexts {
struct Conical2PtCtx { float fP0; };
struct GradientCtx { size_t stopCount; float ts[8]; };
}
void gradient_lookup(const SkRasterPipelineContexts::GradientCtx*, U32 idx,
                     F, F* r, F*, F*, F*) { *r = idx; }
#define U32_(x) uint32_t(x)
#define I32_(x) int32_t(x)
#define HIGHP_STAGE(name, ctx) void name(F& r, F g, F b, F a, ctx)
#include "stages.inc"

int main() {
  std::mt19937 rng(48);
  auto coordinate = [&]() { return (int(rng()%131073)-65536)/256.f; };
  for (int n=0; n<100000; ++n) {
    float x = n%19 ? coordinate() : 0.f;
    float y = n%13 ? coordinate() : 0.f;
    float radius = n%7 ? coordinate() : y;
    SkRasterPipelineContexts::Conical2PtCtx ctx{radius*radius};
    float angle = x, dist = x, strip = x;
    xy_to_unit_angle(angle, y, 0, 0, 0);
    xy_to_radius(dist, y, 0, 0, 0);
    xy_to_2pt_conical_strip(strip, y, 0, 0, &ctx);
    std::array<float,16> row{x,y,ctx.fP0,angle,dist,strip};
    Gradient stops;
    for (int i=0; i<8; ++i) {
      row[6+i] = (rng()%9)/8.f;
      stops.AddColorStop({row[6+i],i});
    }
    stops.SortStopsIfNecessary();
    SkRasterPipelineContexts::GradientCtx table{8};
    for (int i=0; i<8; ++i) table.ts[i] = stops.stops_[i].stop;
    float index = row[14] = row[6+rng()%8];
    gradient(index, 0, 0, 0, &table);
    row[15] = stops.stops_[int(index)].index;
    if (std::fwrite(row.data(),sizeof(float),row.size(),stdout)!=row.size()) return 1;
  }
}
