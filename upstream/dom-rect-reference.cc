// Supply just the four stored doubles to the unchanged Blink accessors.
#include "geometry_util.h"
#include <bit>
#include <cstdint>
#include <iostream>
#include <limits>

namespace blink {
struct Rect {
  double x_, y_, width_, height_;
#include "edges.inc"
};
}

int main() {
  constexpr double inf = std::numeric_limits<double>::infinity();
  constexpr double values[] = {0., -0., -3.25, 11., 1e-290, -1e308, 1e308,
                               -inf, inf, std::numeric_limits<double>::quiet_NaN()};
  for (auto x : values)
    for (auto y : values)
      for (auto w : values)
        for (auto h : values) {
          blink::Rect r{x, y, w, h};
          for (double n : {x, y, w, h, r.top(), r.right(), r.bottom(), r.left()})
            std::cout << std::hex << std::bit_cast<std::uint64_t>(n) << ' ';
          std::cout << '\n';
        }
}
