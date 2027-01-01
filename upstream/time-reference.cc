// Only used by compare-time.sh. The seed is supplied to both implementations.
#include <algorithm>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <random>

namespace base {
using std::bit_cast;
struct TimeDelta {
  int64_t us;
  int64_t InMicroseconds() const { return us; }
};
TimeDelta Microseconds(int64_t us) { return {us}; }
}

struct TimeClamper {
  uint64_t secret_;
#include "resolution.inc"
  base::TimeDelta ClampTimeResolution(base::TimeDelta, bool) const;
  double ThresholdFor(int64_t, int) const;
  static double ToDouble(uint64_t);
  static uint64_t MurmurHash3(uint64_t);
};
#include "methods.inc"

int main() {
  static_assert(std::endian::native == std::endian::little);
  std::mt19937_64 generator(81938);
  for (int i = 0; i < 100000; ++i) {
    TimeClamper clamper{generator()};
    int64_t time = std::bit_cast<int64_t>(generator());
    switch (i % 5) {
      case 0: time = INT64_MIN + i % 1001; break;
      case 1: time = INT64_MAX - i % 1001; break;
      case 2: time = i - 50000; break;
      case 3: time = 10000000000LL + i % 1001 - 500; break;
    }
    int64_t row[] = {std::bit_cast<int64_t>(clamper.secret_), time,
        clamper.ClampTimeResolution({time}, false).us,
        clamper.ClampTimeResolution({time}, true).us};
    if (fwrite(row, sizeof row, 1, stdout) != 1) return 1;
  }
}
