// Adapt the numeric document timeline to Blink's Animation::overallProgress.
#include <algorithm>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <limits>
#include <optional>

struct AnimationTimeDelta {
  double value = 0;
  bool is_zero() const { return value == 0; }
  bool is_inf() const { return std::isinf(value); }
  bool operator<(AnimationTimeDelta rhs) const { return value < rhs.value; }
  double operator/(AnimationTimeDelta rhs) const { return value / rhs.value; }
};
struct Animation {
  bool attached;
  std::optional<AnimationTimeDelta> time;
  AnimationTimeDelta end;
  bool effect() const { return attached; }
  std::optional<AnimationTimeDelta> CurrentTimeInternal() const { return time; }
  AnimationTimeDelta EffectEnd() const { return end; }
  std::optional<double> overallProgress() const;
};
#include "overall.inc"
int main() {
  std::cout << std::setprecision(17);
  for (bool attached : {false, true}) {
    for (double end : {0., 0.001, 1., 125., 1000., 32000., std::numeric_limits<double>::infinity()}) {
      for (double ms : {-100., -0.001, 0., 0.001, 0.125, 1., 3., 62.5, 125., 250., 999.999, 1000., 32000., 90000., std::numeric_limits<double>::quiet_NaN()}) {
        Animation a{attached, std::nullopt, {end}};
        if (!std::isnan(ms)) a.time = AnimationTimeDelta{ms};
        std::cout << attached << ' ' << ms << ' ' << end << ' '
                  << a.overallProgress().value_or(-1) << '\n';
      }
    }
  }
}
