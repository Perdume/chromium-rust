// Condition tokens are deliberately simple. The comparison exercises
// Blink's real operator dispatch, not its tokenizer or declaration parser.
#include <iostream>
#include <random>
#include <string>
#include <vector>

struct CSSParserTokenStream {
  std::vector<std::string> tokens;
  size_t at = 0;
  std::string Peek() const { return at < tokens.size() ? tokens[at] : ""; }
};
bool AtIdent(const std::string& token, const char* name) { return token == name; }
bool ConsumeIfIdent(CSSParserTokenStream& s, const char* name) {
  if (!AtIdent(s.Peek(), name)) return false;
  ++s.at;
  return true;
}
struct CSSSupportsParser {
#include "result.inc"
  Result ConsumeSupportsCondition(CSSParserTokenStream&);
  Result ConsumeSupportsInParens(CSSParserTokenStream& s) {
    if (ConsumeIfIdent(s, "(color:red)")) return Result::kSupported;
    if (ConsumeIfIdent(s, "(color:invalid)")) return Result::kUnsupported;
    return Result::kParseFailure;
  }
};
#include "ops.inc"
#include "condition.inc"

int main() {
  std::mt19937 rng(156);
  for (int i = 0; i < 8192; ++i) {
    CSSParserTokenStream s;
    if (i % 5 == 0) s.tokens.emplace_back("not");
    int n = 1 + rng() % 6;
    for (int j = 0; j < n; ++j) {
      if (j) s.tokens.emplace_back(((i % 3 == 0 ? rng() : i) & 1) ? "and" : "or");
      s.tokens.emplace_back(rng() % 13 == 0 ? "invalid" :
                            rng() % 2 ? "(color:red)" : "(color:invalid)");
    }
    auto result = CSSSupportsParser().ConsumeSupportsCondition(s);
    std::cout << "r" << (result == CSSSupportsParser::Result::kSupported &&
                         s.at == s.tokens.size());
    for (const auto& t : s.tokens) std::cout << ' ' << t;
    std::cout << '\n';
  }
}
