// Minimal test inputs for TextMetrics::GetFontBaseline and Update. No
// OpenType BASE overrides. Only the included Blink code computes offsets.
#include <cstdio>
#include <optional>
#include <random>
namespace V8CanvasTextBaseline {
enum class Enum { kTop, kHanging, kMiddle, kAlphabetic, kIdeographic, kBottom };
}
namespace V8CanvasTextAlign {
enum class Enum { kStart, kEnd, kLeft, kRight, kCenter };
}
enum class TextDirection { kLtr, kRtl };
enum Baseline { kAlphabeticBaseline };
struct Unit {
  float value;
  float ToFloat() const { return value; }
};
struct FontHeight { Unit ascent, descent; };
struct FontMetrics {
  float a, d;
  using ApplyBaselineTable = bool;
  float FloatAscent(Baseline, bool) const { return a; }
  float FloatDescent(Baseline, bool) const { return d; }
  std::optional<float> AlphabeticBaseline() const { return {}; }
  std::optional<float> IdeographicBaseline() const { return {}; }
  std::optional<float> HangingBaseline() const { return {}; }
};
struct SimpleFontData {
  FontHeight em;
  FontMetrics metrics;
  FontMetrics GetFontMetrics() const { return metrics; }
  FontHeight NormalizedTypoAscentAndDescent() const { return em; }
  Unit NormalizedTypoAscent() const { return em.ascent; }
  Unit NormalizedTypoDescent() const { return em.descent; }
};
struct TextMetrics {
  static float GetFontBaseline(V8CanvasTextBaseline::Enum, const SimpleFontData&);
};
#include "baseline.inc"
int main() {
  std::mt19937 gen(156);
  auto sample = [&] { return (gen() % 128000) / 64.f; };
  for (int i = 0; i < 60000; ++i) {
    SimpleFontData f{{{sample()}, {sample()}}, {sample(), sample()}};
    auto baseline = V8CanvasTextBaseline::Enum(i % 6);
    auto align = V8CanvasTextAlign::Enum(i / 6 % 5);
    auto direction = TextDirection(i / 30 % 2);
    double real_width = sample();
    float text_align_dx_;
    V8CanvasTextAlign::Enum ctx_text_align_;
    V8CanvasTextBaseline::Enum ctx_text_baseline_;
#include "align.inc"
    float v[] = {f.em.ascent.value, f.em.descent.value, f.metrics.a, f.metrics.d,
                 float(real_width), text_align_dx_,
                 TextMetrics::GetFontBaseline(baseline, f)};
    if (fwrite(v, sizeof(v), 1, stdout) != 1) return 1;
  }
}
