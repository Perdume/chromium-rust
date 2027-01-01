// Test-only token adapters. The format and technology predicates and
// the argument loop itself are extracted from the pinned Blink source.
#include <algorithm>
#include <iostream>
#include <string>
#include <vector>
using String = std::string;
enum class CSSValueID {
  kInvalid, kCollection, kEmbeddedOpentype, kOpentype, kTruetype, kSVG, kWoff,
  kWoff2, kFeaturesOpentype, kFeaturesAat, kFeaturesGraphite, kColorCOLRv0,
  kColorCOLRv1, kColorSVG, kColorSbix, kColorCBDT, kVariations, kPalettes,
  kIncremental, kAvar2
};
static const char* names[] = {
  "unknown", "collection", "embedded-opentype", "opentype", "truetype", "svg",
  "woff", "woff2", "features-opentype", "features-aat", "features-graphite",
  "color-colrv0", "color-colrv1", "color-svg", "color-sbix", "color-cbdt",
  "variations", "palettes", "incremental", "avar2"
};
bool EqualIgnoringAsciiCase(String a, String b) {
  auto lower = [](char c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; };
  return std::equal(a.begin(), a.end(), b.begin(), b.end(),
                    [&](char x, char y) { return lower(x) == lower(y); });
}
CSSValueID CssValueKeywordID(String name) {
  for (size_t i = 0; i < std::size(names); ++i)
    if (EqualIgnoringAsciiCase(name, names[i])) return CSSValueID(i);
  return CSSValueID::kInvalid;
}
struct RuntimeEnabledFeatures {
  static bool FontFormatAvar2Enabled() { return false; }
  static bool IncrementalFontTransferEnabled() { return false; }
};
enum class CSSParserTokenType { kCommaToken, kOther };
struct CSSIdentifierValue {
  String value;
  CSSValueID GetValueID() const { return CssValueKeywordID(value); }
  CSSParserTokenType GetType() const {
    return value == "," ? CSSParserTokenType::kCommaToken : CSSParserTokenType::kOther;
  }
};
struct CSSParserTokenStream {
  std::vector<CSSIdentifierValue> tokens;
  size_t i = 0;
  bool AtEnd() const { return i == tokens.size(); }
  CSSIdentifierValue& Peek() { return tokens.at(i); }
};
namespace css_parsing_utils {
template<CSSValueID... Ids>
CSSIdentifierValue* ConsumeIdent(CSSParserTokenStream& s) {
  if (s.AtEnd() || !((s.Peek().GetValueID() == Ids) || ...)) return nullptr;
  return &s.tokens[s.i++];
}
bool ConsumeCommaIncludingWhitespace(CSSParserTokenStream& s) {
  if (s.AtEnd() || s.Peek().GetType() != CSSParserTokenType::kCommaToken) return false;
  ++s.i;
  return true;
}
#include "predicates.inc"
}
#include "format.inc"
struct Source { void AppendTechnology(CSSValueID) {} };
CSSValueID ValueIDToTechnology(CSSValueID id) { return id; }
Source* Parse(Source* uri_value, CSSParserTokenStream& stream) {
#include "tech.inc"
  return uri_value;
}
int main() {
  for (auto name : names) std::cout << "f" << IsSupportedFontFormat(name) << ' ' << name << '\n';
  for (auto name : {"TRUETYPE-variations", "WOFF-variations", "woff2-variations",
                    "opentype-variations", "svg-variations", "unknown-variations"})
    std::cout << "f" << IsSupportedFontFormat(name) << ' ' << name << '\n';
  const String atoms[] = {"variations", "features-opentype", "VaRIaTiONS", "color-svg",
                          "features-graphite", "unknown", "incremental", "\"variations\""};
  for (unsigned bits = 0; bits < 4096; ++bits) {
    CSSParserTokenStream stream;
    String css;
    auto push = [&](String s) { css += " " + s; stream.tokens.push_back({s}); };
    constexpr unsigned count = 4;
    for (unsigned j = 0; j < count; ++j) {
      if (j && !(bits & 2048)) push(",");
      push(atoms[(bits >> (3 * j)) & 7]);
    }
    if (bits % 29 == 0) push(",");
    Source source;
    std::cout << "t" << (Parse(&source, stream) != nullptr) << css << '\n';
  }
  for (auto name : {"features-aat", "color-colrv0", "color-colrv1", "color-sbix",
                    "color-cbdt", "palettes"}) {
    CSSParserTokenStream s{{{name}}};
    Source source;
    std::cout << "t" << (Parse(&source, s) != nullptr) << ' ' << name << '\n';
  }
}
