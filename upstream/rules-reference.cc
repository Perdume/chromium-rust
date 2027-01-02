// Provide already serialized selectors, declaration blocks and children.
// Include Chromium's two serialization algorithms verbatim from the pin.
#include <iostream>
#include <string>
#include <vector>

using String = std::string;
struct StringBuilder {
  String text;
  bool empty() const { return text.empty(); }
  void Append(const String& s) { text += s; }
  void Append(char c) { text += c; }
  void Append(const StringBuilder& s) { text += s.text; }
  String ReleaseString() { return text; }
};
struct CSSRule {
  String text;
  String cssText() const { return text; }
};
struct CSSGroupingRule {
  mutable std::vector<CSSRule> items;
  CSSRule* ItemInternal(unsigned i) const { return &items.at(i); }
  unsigned length() const { return items.size(); }
  void AppendCSSTextForItems(StringBuilder&) const;
};
struct Block {
  String text;
  const Block& Properties() const { return *this; }
  String AsText() const { return text; }
};
struct CSSStyleRule : CSSGroupingRule {
  String selector;
  const Block* style_rule_;
  String selectorText() const { return selector; }
  String cssText() const;
};
#include "blink.inc"

void field(const String& s) {
  for (unsigned char c : s)
    if (c == '\n') std::cout << "\\n";
    else std::cout << c;
}
int main() {
  for (const auto head : {"a", "p, .x", "& > li", "#한글", "@media screen", "@supports (display: grid)"}) {
    for (const auto body : {"", "color: red;", "--a: 1; display: grid;"}) {
      if (head[0]=='@' && *body) continue;
      for (int mask=0; mask<64; ++mask) {
        CSSStyleRule r;
        Block block{body};
        r.style_rule_=&block;
        r.selector=head;
        const String children[]={"","p { }","a { color: red; }","@media all {\n  div { }\n}"};
        std::cout << head << '\t' << body;
        for (int i=0; i<3; ++i) {
          const auto& child=children[(mask>>(2*i))&3];
          r.items.push_back({child});
          std::cout << '\t';
          field(child);
        }
        std::cout << '\t';
        if (head[0]=='@') {
          StringBuilder result{head};
          r.AppendCSSTextForItems(result);
          field(result.text);
        } else field(r.cssText());
        std::cout << '\n';
      }
    }
  }
}
