// Standalone adapters for the pinned V8 string views. Keep denormals enabled.
#include <algorithm>
#include <bit>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <random>
#include <string_view>
#include "src/base/numbers/double.h"
#include "src/base/numbers/dtoa.h"
#include "third_party/dragonbox/src/include/dragonbox/dragonbox.h"

void V8_Fatal(const char*, ...) { std::abort(); }
namespace v8::base {
struct FPU { static bool GetFlushDenormals() { return false; } };
}
namespace v8::internal {
#define FPCLASSIFY_NAMESPACE std
constexpr uint32_t kMaxUInt32 = UINT32_MAX;
constexpr int kCharSize = sizeof(char);
constexpr bool DEBUG_BOOL = false;
bool IsInt32Double(double x) {
  return x >= INT32_MIN && x <= INT32_MAX && x == std::trunc(x);
}
int FastD2I(double x) { return static_cast<int>(x); }
void DeleteArray(char* p) { delete[] p; }
void MemCopy(void* to, const void* from, size_t n) { std::memcpy(to, from, n); }
double Modulo(double x, double y) { return std::fmod(x, y); }
std::string_view IntToStringView(int, base::Vector<char>);
#include "format.inc"
}

int main() {
  using namespace v8::internal;
  std::ios::sync_with_stdio(false);
  std::mt19937_64 rng(0x1732e034ULL);
  constexpr double edges[] = {0., -0., .5, -.5, 1.25, 2.55, -0.004, 0.125,
    9.999, 1e-6, 1e-7, 1e20, 1e21, 1e22, 1e-100, 1e-101, 1e-300};
  char chars[2200];
  auto buf = v8::base::ArrayVector(chars);
  for (int i = 0; i < 100000; ++i) {
    double x;
    do { x = std::bit_cast<double>(rng()); } while (!std::isfinite(x));
    int f = rng() % 101, p = 1 + rng() % 100, radix = 2 + rng() % 34;
    if (radix >= 10) ++radix;
    if (i < 2047 * 4) {
      // Every exponent with both sides of the power-of-two boundary.
      uint64_t bits = (uint64_t(i / 4) << 52);
      constexpr uint64_t offsets[] = {0, 1, (1ULL << 52) - 2, (1ULL << 52) - 1};
      x = std::bit_cast<double>(bits + offsets[i % 4]);
    } else if (i < 20000) {
      x = edges[i / 101 % std::size(edges)];
      f = i % 101;
      p = 1 + i % 100;
    } else if (i < 50000) {
      int power = int(rng() % 150) - 75;
      x = std::ldexp(std::generate_canonical<double, 53>(rng) - .5, power);
      f %= 21;
    }
    std::cout << std::bit_cast<uint64_t>(x) << ' ' << f << ' ' << p << ' ' << radix;
    std::cout << ' ' << DoubleToStringView(x, buf);
    std::cout << ' ' << DoubleToFixedStringView(x, f, buf);
    std::cout << ' ' << DoubleToPrecisionStringView(x, p, buf);
    std::cout << ' ' << DoubleToExponentialStringView(x, f, buf);
    std::cout << ' ' << DoubleToExponentialStringView(x, -1, buf);
    std::cout << ' ' << (x == 0 ? "0" : DoubleToRadixStringView(x, radix, buf)) << '\n';
  }
  return std::cout.flush() ? 0 : 1;
}
