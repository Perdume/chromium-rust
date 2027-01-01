// Chromium's integer conversion and ParseAccessControlMaxAge. The reference
// only needs whole-second durations and ASCII input.
#include <algorithm>
#include <cstdint>
#include <iostream>
#include <limits>
#include <optional>
#include <string>
#include <string_view>

namespace base {
namespace internal {
bool IsAsciiWhitespace(char c) { return c == ' ' || (c >= 9 && c <= 13); }
#include "number.inc"
}
#include "int64.inc"
struct TimeDelta {
  int64_t value = 0;
  constexpr int64_t InSeconds() const { return value; }
  constexpr bool operator==(const TimeDelta&) const = default;
};
constexpr TimeDelta Seconds(int64_t seconds) { return {seconds}; }
constexpr TimeDelta Hours(int64_t hours) { return Seconds(hours * 3600); }
}
#include "age.inc"

int main() {
  auto emit = [](const std::optional<std::string>& value) {
    std::cout << value.value_or("<absent>") << '\t'
              << ParseAccessControlMaxAge(value).InSeconds() << '\n';
  };
  emit(std::nullopt);
  for (int i = -50000; i < 50000; ++i) emit(std::to_string(i));
  for (auto text : {"", " 3", "7 ", "+", "-", "+0", "-0", "+12", "1.5", "05",
                    "9e2", "1, 2", "9223372036854775807", "9223372036854775808",
                    "-9223372036854775808", "-9223372036854775809"})
    emit(text);
}
