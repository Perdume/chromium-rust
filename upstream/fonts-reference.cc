// Stand-ins for integer CSS weights 1..1000. The ordering and distance
// computation are taken directly from the checked Chromium source.
#include <algorithm>
#include <cassert>
#include <cstdint>
#include <cstdio>
#include <random>
#define DCHECK(condition) assert(condition)
using FontSelectionValue = int;
struct Range {
  int minimum, maximum;
  bool IsValid() const { return minimum <= maximum; }
  bool Includes(int x) const { return minimum <= x && x <= maximum; }
};
struct FontSelectionCapabilities { Range weight; };
struct FontSelectionAlgorithm {
  struct DistanceResult { int distance, value; };
  struct Request { int weight; } request_;
  FontSelectionCapabilities capabilities_bounds_;
  DistanceResult WeightDistance(FontSelectionCapabilities) const;
};
#include "selection.inc"
int main() {
  std::mt19937 rng(156);
  for (int i = 0; i < 100000; ++i) {
    int request = i % 1000 + 1;
    int a = rng() % 1000 + 1;
    int b = i % 2 ? a : rng() % 1000 + 1;
    if (a > b) std::swap(a, b);
    int lo = a - rng() % a;
    int hi = b + rng() % (1001 - b);
    FontSelectionAlgorithm algo{{request}, {{lo, hi}}};
    int d = algo.WeightDistance({{a, b}}).distance;
    for (int n : {request, a, b, lo, hi, d}) {
      auto value = uint16_t(n);
      if (fwrite(&value, sizeof(value), 1, stdout) != 1) return 1;
    }
  }
}
