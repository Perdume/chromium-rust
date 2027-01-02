// Blink time deltas in milliseconds for non-negative active times.
#include <cassert>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <limits>
#include <optional>
#define DCHECK(x) assert(x)
#define ANIMATION_TIME_DELTA_FROM_SECONDS(x) AnimationTimeDelta(1000*(x))
struct AnimationTimeDelta {
  double ms;
  AnimationTimeDelta(double value=0) : ms(value) {}
  bool is_inf() const { return std::isinf(ms); }
  bool operator==(const AnimationTimeDelta&) const = default;
  auto operator<=>(const AnimationTimeDelta&) const = default;
  AnimationTimeDelta operator-(AnimationTimeDelta b) const { return ms-b.ms; }
  double operator/(AnimationTimeDelta b) const { return ms/b.ms; }
};
struct Timing {
  enum Phase { kPhaseBefore, kPhaseActive, kPhaseAfter };
  enum class PlaybackDirection { NORMAL, REVERSE, ALTERNATE_NORMAL, ALTERNATE_REVERSE };
};
namespace TimingCalculations {
#include "iteration.inc"
}
int main() {
  using namespace TimingCalculations;
  std::cout << std::setprecision(17);
  for (auto phase : {Timing::kPhaseBefore, Timing::kPhaseActive, Timing::kPhaseAfter})
  for (double duration : {0., 0.001, 12.5, 1000.})
  for (double count : {0., 0.25, 1., 2., 3.5, 8.})
  for (double start : {0., 0.25, 1., 2.5})
  for (double portion : {0., 0.25, 0.5, 0.8, 1.}) {
    if ((phase==Timing::kPhaseBefore && portion!=0) || (phase==Timing::kPhaseAfter && portion!=1)) continue;
    double length=duration*count, active=length*portion;
    auto overall=CalculateOverallProgress(phase,active,duration,count,start);
    auto simple=CalculateSimpleIterationProgress(phase,overall,start,active,length,count);
    auto index=CalculateCurrentIteration(phase,active,count,overall,simple);
    for (int dir=0;dir<4;++dir) {
      auto progress=CalculateDirectedProgress(simple,index,Timing::PlaybackDirection(dir));
      std::cout<<phase<<' '<<duration<<' '<<count<<' '<<start<<' '<<active<<' '<<dir<<' '<<*index<<' '<<*progress<<'\n';
    }
  }
}
