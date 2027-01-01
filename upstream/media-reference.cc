// Reference-only harness for the extracted Blink comparison functions.
#include <bit>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <random>

enum class MediaQueryOperator { kLt, kLe, kEq, kGe, kGt, kNone };
struct LayoutUnit {
  static constexpr int kFixedPointDenominator = 64;
#include "epsilon.inc"
};
#include "methods.inc"

int main() {
  static_assert(std::endian::native == std::endian::little);
  std::mt19937_64 random(738922);
  for (int i = 0; i < 100000; ++i) {
    const double actual = (random() % 1000000) / 64.;
    double target = (random() % 1000000) / 64.;
    switch (i % 5) {
      case 0: target = -target; break;
      case 1: target = actual; break;
      case 2: target = actual + (int(random() % 3) - 1) / 64.; break;
      case 3: target = actual + (int(random() % 101) - 50) / 2048.; break;
    }
    const auto op = static_cast<MediaQueryOperator>((i / 5) % 5);
    uint64_t row[] = {std::bit_cast<uint64_t>(actual), std::bit_cast<uint64_t>(target),
                      static_cast<uint64_t>(op), CompareValue(actual,target,op),
                      CompareDoubleValue(actual,target,op)};
    if (fwrite(row, sizeof row, 1, stdout) != 1) return 1;
  }
}
