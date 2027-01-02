// Blink animation_clock.cc with integer microseconds and a manual TickClock.
#include <cassert>
#include <cstdint>
#include <iostream>
#define DCHECK_GE(x,y) assert((x) >= (y))
namespace base {
using TimeDelta = int64_t;
using TimeTicks = int64_t;
constexpr TimeDelta Seconds(double s) { return TimeDelta(s * 1000000); }
struct TickClock {
    TimeTicks now = 0;
    TimeTicks NowTicks() const { return now; }
};
}
struct AnimationClock {
    static unsigned currently_running_task_;
    unsigned task_for_which_time_was_calculated_ = 0;
    bool can_dynamically_update_time_ = true;
    base::TimeTicks time_ = 0;
    base::TickClock* clock_;
    void UpdateTime(base::TimeTicks time);
    base::TimeTicks CurrentTime();
};
#include "clock.inc"
int main() {
    base::TickClock host;
    AnimationClock clock;
    clock.clock_ = &host;
    for (int seed : {0, 100, 16666, 16667, 123456789}) {
        for (int delta : {-1, 0, 1, 16665, 16666, 16667, 33331, 33332, 45001, 250000, 1000001}) {
            for (bool dynamic : {false, true}) {
                for (bool next : {false, true}) {
                    ++clock.currently_running_task_;
                    clock.time_ = 0;
                    clock.UpdateTime(seed);
                    clock.can_dynamically_update_time_ = dynamic;
                    host.now = seed + delta;
                    if (next) ++clock.currently_running_task_;
                    const auto first = clock.CurrentTime();
                    host.now += 50000;
                    const auto second = clock.CurrentTime();
                    ++clock.currently_running_task_;
                    clock.can_dynamically_update_time_ = true;
                    const auto later = clock.CurrentTime();
                    clock.UpdateTime(seed);
                    std::cout << seed << ' ' << delta << ' ' << dynamic << ' '
                              << next << ' ' << first << ' ' << second << ' '
                              << later << ' ' << clock.CurrentTime() << '\n';
                }
            }
        }
    }
}
