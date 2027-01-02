// Inputs are normalized selector lists, ordinary identifiers and serialized
// declarations. Blink performs the search and both levels of serialization.
#include <iostream>
#include <memory>
#include <string>
#include <vector>

using String = std::string;
using KeyframeOffset = String;
using wtf_size_t = size_t;
template <typename T> using Vector = std::vector<T>;
struct CSSParserContext {};
struct CSSParser {
  static std::unique_ptr<Vector<KeyframeOffset>> ParseKeyframeKeyList(
      const CSSParserContext*, const String& key) {
    auto keys = std::make_unique<Vector<KeyframeOffset>>();
    for (size_t start = 0; start < key.size();) {
      auto end = key.find(", ", start);
      keys->push_back(key.substr(start, end - start));
      if (end == String::npos) break;
      start = end + 2;
    }
    return keys;
  }
};
struct StringBuilder {
  String text;
  void Append(const String& s) { text += s; }
  void Append(char c) { text += c; }
  String ReleaseString() { return text; }
};
void SerializeIdentifier(const String& id, StringBuilder& b) { b.Append(id); }
struct Properties {
  String text;
  String AsText() const { return text; }
};
struct StyleRuleKeyframe {
  String key;
  Properties* properties_;
  String KeyText() const { return key; }
  auto Keys() const { return *CSSParser::ParseKeyframeKeyList(nullptr, key); }
  String CssText() const;
};
struct StyleRuleKeyframes {
  Vector<StyleRuleKeyframe*> keyframes_;
  const auto& Keyframes() const { return keyframes_; }
  int FindKeyframeIndex(const CSSParserContext*, const String&) const;
};
struct CSSKeyframesRule {
  StyleRuleKeyframes* keyframes_rule_;
  bool prefixed;
  bool IsVendorPrefixed() const { return prefixed; }
  String name() const { return "slide"; }
  unsigned length() const { return keyframes_rule_->Keyframes().size(); }
  String cssText() const;
};
#include "blink.inc"

int main() {
  const String keys[] = {"0%", "50%", "100%", "25%, 75%", "75%, 25%"};
  Properties blocks[] = { {""}, {"left: 0px;"}, {"opacity: 0.5;"} };
  for (int mask = 0; mask < 625; ++mask) {
    StyleRuleKeyframes rules;
    StyleRuleKeyframe frames[4];
    int v = mask;
    for (int i = 0; i < 4; ++i) {
      frames[i] = {keys[v % 5], &blocks[i % 3]};
      rules.keyframes_.push_back(&frames[i]);
      v /= 5;
    }
    CSSKeyframesRule rule{&rules, bool(mask % 2)};
    std::cout << rule.prefixed;
    for (const auto& f : frames) std::cout << '\t' << f.key;
    for (const auto& key : keys)
      std::cout << '\t' << rules.FindKeyframeIndex(nullptr, key);
    std::cout << '\t';
    for (char c : rule.cssText()) std::cout << (c == '\n' ? '|' : c);
    std::cout << '\n';
  }
}
