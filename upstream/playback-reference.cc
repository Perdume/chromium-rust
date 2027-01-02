// Compile Blink's timeline conversions with a single controllable timeline.
// Values are milliseconds and playback rate is one.
#include <cassert>
#include <iostream>
#include <optional>
#define DCHECK(x) assert(x)
using AnimationTimeDelta = double;
struct Timeline {
  double time;
  bool IsActive() const { return true; }
  bool IsProgressBased() const { return false; }
  std::optional<double> CurrentTime() const { return time; }
};
struct Animation {
  Timeline* timeline_;
  double playback_rate_ = 1;
  std::optional<double> start_time_;
  std::optional<double> CalculateStartTime(double) const;
  std::optional<double> CalculateCurrentTime() const;
};
#include "blink.inc"
int main() {
  for (int now : {0, 125, 250, 375, 500, 1000}) {
    Timeline timeline{double(now)};
    Animation a{&timeline};
    for (int time : {0, 125, 250, 500, 625, 875}) {
      a.start_time_ = time;
      std::cout << now << " " << time << " " << *a.CalculateStartTime(time)
                << " " << *a.CalculateCurrentTime() << "\n";
    }
  }
}
