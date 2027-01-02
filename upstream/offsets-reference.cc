// Minimal type adapters for Blink's GetComputedOffsets on document timelines.
#include <cassert>
#include <cmath>
#include <iomanip>
#include <iostream>
#include <limits>
#include <optional>
#include <vector>

#define DCHECK(x) assert(x)
#define DCHECK_GE(x, y) assert((x) >= (y))
using wtf_size_t = size_t;
template <class T> using Vector = std::vector<T>;
template <class T> using HeapVector = std::vector<T>;
struct TimelineOffset {
  enum class NamedRange { kNone };
  NamedRange name = NamedRange::kNone;
};
struct Keyframe {
  static constexpr double kNullComputedOffset = std::numeric_limits<double>::quiet_NaN();
  std::optional<double> offset;
  std::optional<double> Offset() const { return offset; }
  std::optional<TimelineOffset> GetTimelineOffset() const { return std::nullopt; }
};
struct KeyframeEffectModelBase {
  enum class OffsetType { kComputed, kSpecified, kTimeline };
  template <class K>
  static Vector<double> GetComputedOffsets(const HeapVector<K>&);
};
#include "offsets.inc"

void generate(Vector<Keyframe>& frames, double last) {
  Vector<const Keyframe*> input;
  for (const auto& f : frames) input.push_back(&f);
  auto out = KeyframeEffectModelBase::GetComputedOffsets(input);
  std::cout << frames.size();
  for (const auto& f : frames) std::cout << ' ' << f.offset.value_or(-1);
  for (auto v : out) std::cout << ' ' << v;
  std::cout << '\n';
  if (frames.size() == 6) return;
  for (double x : {-1., 0., 0.125, 0.5, 0.9, 1.}) {
    if (x >= 0 && x < last) continue;
    frames.push_back({x < 0 ? std::nullopt : std::optional<double>(x)});
    generate(frames, std::max(x, last));
    frames.pop_back();
  }
}

int main() {
  std::cout << std::setprecision(17);
  Vector<Keyframe> frames;
  generate(frames, 0);
}
