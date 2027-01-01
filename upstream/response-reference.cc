// Isolated Blink Response checks. No JS engine or network code is linked.
#include <cstdint>
#include <iostream>
#include <string>
using UChar = char16_t;
using String = std::u16string;
#include "response.inc"

int main() {
  for (unsigned i = 0; i <= UINT16_MAX; ++i) {
    std::cout.put(IsNullBodyStatus(uint16_t(i)));
    std::cout.put(IsValidReasonPhrase(String(1, UChar(i))));
  }
}
