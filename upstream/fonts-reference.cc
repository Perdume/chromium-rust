// Only build the pinned Blink types and algorithm for differential tests.
// Stand-ins for allocation, exports, unused declarations and numeric clamping.
#include <algorithm>
#include <cassert>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <random>
#define DCHECK(condition) assert(condition)
#define USING_FAST_MALLOC(name)
#define PLATFORM_EXPORT
struct String;
struct HashTableDeletedValueType {};
template <class T, class N> constexpr T ClampTo(N x) {
  return static_cast<T>(std::clamp(x, N(std::numeric_limits<T>::lowest()),
                                    N(std::numeric_limits<T>::max())));
}
#include "selection.inc"
using V = FontSelectionValue;
using Caps = FontSelectionCapabilities;
using Range = FontSelectionRange;

static void emit(V n) {
  int16_t value = n.RawValue();
  if (fwrite(&value, sizeof(value), 1, stdout) != 1) std::abort();
}
int main() {
  std::mt19937 rng(156);
  // Retain the original suite of integer weight cases.
  for (int i = 0; i < 100000; ++i) {
    int request = i % 1000 + 1;
    int a = rng() % 1000 + 1;
    int b = i % 2 ? a : rng() % 1000 + 1;
    if (a > b) std::swap(a, b);
    int lo = a - rng() % a;
    int hi = b + rng() % (1001 - b);
    FontSelectionAlgorithm algo({V(request), {}, {}}, {Range(V(0)), Range(V(0)), {V(lo), V(hi)}});
    for (int n : {request, a, b, lo, hi}) emit(V(n));
    emit(algo.WeightDistance({Range(V(0)), Range(V(0)), {V(a), V(b)}}).distance);
  }
  auto value = [&](int lo, int hi) {
    return V((lo + int(rng() % (hi-lo+1))) / 4.0f);
  };
  auto range = [&](int lo, int hi) {
    V a = value(lo,hi);
    V b = rng()%2 ? a : value(lo,hi);
    return Range(std::min(a,b),std::max(a,b));
  };
  auto face = [&]() {
    return Caps{range(0,1000),range(-360,360),range(4,4000)};
  };
  for (int i=0; i<100000; ++i) {
    V width = i%5 == 0 ? V(100) : value(0,1000);
    V slope = i%5 == 0 ? V(((i/5)%3-1)*14) : value(-360,360);
    V weight = i%5 == 0 ? V(400+100*((i/5)%2)) : value(4,4000);
    Caps a = face(), b = face(), bounds;
    if (i%3 != 0) b.width = a.width;
    if (i%3 == 2) b.slope = a.slope;
    bounds.Expand(a);
    bounds.Expand(b);
    FontSelectionAlgorithm algo({weight,width,slope},bounds);
    for (V n : {width,slope,weight}) emit(n);
    for (Caps c : {a,b}) {
      for (Range r : {c.width,c.slope,c.weight}) {
        emit(r.minimum);
        emit(r.maximum);
      }
      emit(algo.StretchDistance(c).distance);
      emit(algo.StyleDistance(c).distance);
      emit(algo.WeightDistance(c).distance);
    }
    emit(V(int(algo.IsBetterMatchForRequest(a,b))));
  }
}
