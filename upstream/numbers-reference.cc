// Standalone test driver for the pinned V8 parser fragments. Generates
// native-endian vectors. No JS runtime or Chromium installation is required.
#include <climits>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <random>
#include <string>
#include <vector>
#include "src/base/bits.h"
#include "src/base/numbers/double.h"
#include "src/base/numbers/strtod.h"
#include "fast_float/fast_float.h"

namespace v8::base { using uc16 = uint16_t; }
namespace v8::internal {
constexpr uint64_t kQuietNaNMask = uint64_t{0xfff} << 51;
constexpr uint32_t kMaxUInt32 = UINT32_MAX;
constexpr double V8_INFINITY = std::numeric_limits<double>::infinity();
enum ConversionFlag { ALLOW_TRAILING_JUNK, ALLOW_NON_DECIMAL_PREFIX };
// Only ASCII prefixes are generated, so no ICU dependency is needed here.
bool IsWhiteSpaceOrLineTerminator(uint16_t c) {
  return c == ' ' || (c >= 9 && c <= 13);
}
#define SLOW_DCHECK(x) DCHECK(x)
namespace {
#include "v8-methods.inc"
}
}

template <typename T> void write_word(T value) {
  if (fwrite(&value, sizeof(value), 1, stdout) != 1) std::abort();
}

int main() {
  using namespace v8::internal;
  std::mt19937_64 rng(0x76f0d831ULL);
  const char alphabet[] = "0123456789abcdefghijklmnopqrstuvwxyz";
  const char* prefixes[] = {"", " ", "\t-", "+", "  +", "-", "-000", "0"};
  const char* suffixes[] = {"", ".e3", "_0", "x", "junk", "e", "e+", "e-"};
  std::mt19937_64 strict_rng(0x36aed560ULL);
  for (int i = 0; i < 100000; ++i) {
    const double x = std::bit_cast<double>(rng());
    write_word(x);
    write_word(DoubleToInt32(x));
    int radix = i%36 == 0 ? 0 : 1+i%36;
    std::string integer = prefixes[rng()%8];
    int base = radix == 0 ? 10 : radix;
    if ((!radix || radix == 16) && rng()%2) {
      integer += rng()%2 ? "0x" : "0X";
      base = 16;
    }
    const int count = rng() % (i%11 == 0 ? 1100 : 160);
    for (int j = 0; j < count; ++j) {
      char c = alphabet[rng()%base];
      if (c >= 'a' && rng()%2) c -= 32;
      integer += c;
    }
    integer += suffixes[rng()%8];
    // Cover all bases for 10..60 digits of repeated '1'. This exposes
    // accumulation-order differences in older builds of chromium-rust.
    if (i < 35*51) {
      radix = 2 + i / 51;
      integer.assign(10 + i % 51, '1');
    }
    auto bytes = reinterpret_cast<const uint8_t*>(integer.data());
    std::vector<uint16_t> units(integer.begin(),integer.end());
    double n = (i & 1)
        ? NumberParseIntHelper(bytes,radix,integer.size()).GetResult()
        : NumberParseIntHelper(units.data(),radix,units.size()).GetResult();
    write_word(int32_t(radix));
    write_word(uint32_t(integer.size()));
    std::fwrite(integer.data(), 1, integer.size(), stdout);
    write_word(n);

    std::string decimal = prefixes[rng()%8];
    const int length = rng() % (i%13 == 0 ? 1200 : 42);
    const int dot = rng() % (length+2);
    for (int j = 0; j <= length; ++j) {
      if (j == dot) decimal += '.';
      if (j < length) decimal += alphabet[rng()%10];
    }
    if (rng()%4) {
      decimal += rng()%2 ? 'e' : 'E';
      int power = int(rng()%660)-335-std::min(length,dot);
      if (power >= 0 && rng()%2) decimal += '+';
      decimal += std::to_string(power);
    }
    decimal += suffixes[rng()%8];
    auto begin = reinterpret_cast<const uint8_t*>(decimal.data());
    std::vector<uint16_t> wide(decimal.begin(),decimal.end());
    wide.push_back(0);
    double d = (i & 1) ? InternalStringToDouble(begin,begin+decimal.size(),
                                                ALLOW_TRAILING_JUNK,JunkStringValue())
                       : InternalStringToDouble(wide.data(),wide.data()+decimal.size(),
                                                ALLOW_TRAILING_JUNK,JunkStringValue());
    write_word(uint32_t(decimal.size()));
    std::fwrite(decimal.data(), 1, decimal.size(), stdout);
    write_word(d);

    std::string strict;
    if (i % 2 == 0) {
      strict = decimal;
      if (i % 4 == 0) strict = std::to_string(x);
    } else {
      constexpr int bases[] = {2, 8, 16};
      int index = strict_rng() % 3;
      int base = bases[index];
      strict = strict_rng()%7 == 0 ? "-0" : " 0";
      strict += "bBoOxX"[index*2 + strict_rng()%2];
      int count = strict_rng() % (i%11 == 1 ? 1100 : 80);
      for (int j = 0; j < count; ++j) strict += alphabet[strict_rng()%base];
      strict += strict_rng()%5 ? " " : "!";
    }
    auto first = reinterpret_cast<const uint8_t*>(strict.data());
    std::vector<uint16_t> data(strict.begin(), strict.end());
    data.push_back(0);
    double converted = (i & 2)
        ? InternalStringToDouble(first,first+strict.size(),ALLOW_NON_DECIMAL_PREFIX,0)
        : InternalStringToDouble(data.data(),data.data()+strict.size(),ALLOW_NON_DECIMAL_PREFIX,0);
    write_word(uint32_t(strict.size()));
    std::fwrite(strict.data(), 1, strict.size(), stdout);
    write_word(converted);
  }
}
