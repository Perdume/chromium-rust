// Compile timing helpers extracted from Blink's css_animations.cc.
// Inputs are binary fractions so the time adapter and JS round-trip exactly.
#include <algorithm>
#include <compare>
#include <iostream>
#include <optional>
struct AnimationTimeDelta {
  double seconds = 0;
  bool is_zero() const { return seconds == 0; }
  AnimationTimeDelta operator-() const { return {-seconds}; }
  AnimationTimeDelta operator+(AnimationTimeDelta b) const { return {seconds+b.seconds}; }
  AnimationTimeDelta operator-(AnimationTimeDelta b) const { return {seconds-b.seconds}; }
  AnimationTimeDelta operator*(double n) const { return {seconds*n}; }
  auto operator<=>(const AnimationTimeDelta&) const = default;
};
struct AnimationEffect {
  AnimationTimeDelta start_delay, active_duration, iteration_duration;
  AnimationTimeDelta end_delay{};
  double current_iteration = 0, iteration_start = 0;
  const auto& NormalizedTiming() const { return *this; }
  const auto& SpecifiedTiming() const { return *this; }
  std::optional<double> CurrentIteration() const { return current_iteration; }
};
#include "blink.inc"

int main() {
  for (double delay : {-0.0625, 0., 0.0625, 0.25}) {
    for (double duration : {0.125, 0.25, 0.5}) {
      for (int count : {1, 2, 3}) {
        AnimationEffect effect{{delay}, {duration * count}, {duration}};
        std::cout << delay << " " << duration << " " << count << " "
                  << IntervalStart(effect).seconds;
        for (int i = 1; i < count; ++i) {
          effect.current_iteration = i;
          std::cout << "," << IterationElapsedTime(effect, i - 1).seconds;
        }
        const auto start = StartTimeFromDelay(effect.start_delay).seconds;
        std::cout << "," << IntervalEnd(effect).seconds << "/"
                  << start << "," << start << "," << duration << "\n";
      }
    }
  }
}
