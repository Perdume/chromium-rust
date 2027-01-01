// Test-only adapters for the generated dictionary and exception bindings.
// Algorithm bodies are extracted from the SHA-256 checked Blink revision.
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <numbers>
#include <random>
#include <string>
#include <initializer_list>

using String = std::string;
String StrCat(std::initializer_list<String>) { return {}; }
enum class DOMExceptionCode { kSyntaxError };
struct ExceptionState {
  bool threw = false;
  void ThrowDOMException(DOMExceptionCode, String) { threw = true; }
};
struct Pattern {
  enum RepeatMode { kRepeatModeNone, kRepeatModeX, kRepeatModeY, kRepeatModeXY };
};
struct CanvasPattern {
  static Pattern::RepeatMode ParseRepetitionType(const String&, ExceptionState&);
};
#include "pattern.inc"

struct DOMMatrix2DInit {
  unsigned mask;
  double v[12];
#define FIELD(Name, name, i) \
  bool has##Name() { return mask & (1 << i); } \
  double name() { return v[i]; } \
  void set##Name(double n) { v[i] = n; mask |= 1 << i; }
  FIELD(A, a, 0) FIELD(B, b, 1) FIELD(C, c, 2)
  FIELD(D, d, 3) FIELD(E, e, 4) FIELD(F, f, 5)
  FIELD(M11, m11, 6) FIELD(M12, m12, 7) FIELD(M21, m21, 8)
  FIELD(M22, m22, 9) FIELD(M41, m41, 10) FIELD(M42, m42, 11)
#undef FIELD
};
struct DOMMatrixReadOnly {
  static bool ValidateAndFixup2D(DOMMatrix2DInit*);
};
#include "matrix.inc"
constexpr float kTwoPiFloat = 2 * std::numbers::pi_v<float>;
#define DCHECK(...)
#define DCHECK_GE(...)
#define DCHECK_LT(...)
#include "angles.inc"

template <typename T> void emit(const T& x) {
  std::fwrite(&x, sizeof(x), 1, stdout);
}
int main() {
  for (String name : {"", "repeat", "repeat-x", "repeat-y", "no-repeat",
                      "repeat ", "REPEAT", "undefined", "null", "repeat-Z"}) {
    ExceptionState ex;
    auto mode = CanvasPattern::ParseRepetitionType(name, ex);
    emit(uint8_t(name.size()));
    std::fwrite(name.data(), 1, name.size(), stdout);
    emit(uint8_t(ex.threw ? 255 : mode));
  }
  std::mt19937 rng(4912);
  for (int i = 0; i < 100000; ++i) {
    DOMMatrix2DInit init{unsigned(i % 4096), {}};
    for (int k = 0; k < 12; ++k) {
      init.v[k] = (rng() % 23 == 0) ? NAN : (int(rng() % 201) - 100) / 8.;
      if (k >= 6 && rng() % 2) init.v[k] = init.v[k-6];
    }
    emit(uint32_t(init.mask));
    emit(init.v);
    emit(uint8_t(DOMMatrixReadOnly::ValidateAndFixup2D(&init)));
    for (int j = 6; j < 12; ++j) emit(init.v[j]);
    auto angle = [&]() { return (int(rng() % 200001) - 100000) * 0.001f; };
    float a = angle(), b = angle();
    if (i % 7 == 0) { a = 0; b = (i % 3 - 1) * kTwoPiFloat; }
    emit(a); emit(b);
    CanonicalizeAngle(&a, &b);
    emit(a); emit(AdjustEndAngle(a, b, i % 2));
  }
}
