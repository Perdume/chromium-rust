#include <cstdint>
#include <iostream>
#include <vector>
template<typename T> using HeapVector = std::vector<T>;
template<typename T> struct Member { T* ptr; Member(T* p):ptr(p) {} T* Get() const {return ptr;} };
struct CascadeLayer {};
struct Sheet;
struct StyleRuleImport {
  Sheet* child;
  unsigned flags;
  bool IsSupported() const { return !(flags & 1); }
  bool MediaQueries() const { return !(flags & 2); }
  bool IsLayered() const { return flags & 4; }
  int GetLayerName() const { return 0; }
  int GetScope() const { return 0; }
  Sheet* GetStyleSheet() const { return (flags & 8) ? nullptr : child; }
};
struct Sheet {
  int id;
  std::vector<Member<StyleRuleImport>> imports;
  auto& ImportRules() { return imports; }
};
bool MatchMediaForAddRules(int, bool matches) { return matches; }
CascadeLayer* GetOrAddSubLayer(CascadeLayer* layer, int) { return layer; }
void AddRulesFromSheet(Sheet* sheet, int medium, int mixins, CascadeLayer* cascade_layer, int) {
#include "imports.inc"
  std::cout << sheet->id << ' ';
}
int main() {
  uint32_t state = 156;
  for (int trial = 0; trial < 1024; ++trial) {
    Sheet sheets[32]{};
    StyleRuleImport edges[32]{};
    for (int i = 1; i < 32; ++i) {
      sheets[i].id = i;
      state = 1664525u * state + 1013904223u;
      unsigned parent = (state >> 8) % i;
      unsigned flags = trial == 0 ? 0 : ((state >> 28) & (state >> 24));
      edges[i] = {&sheets[i], flags};
      sheets[parent].imports.push_back(&edges[i]);
      std::cout << parent << ' ' << flags << ' ';
    }
    AddRulesFromSheet(&sheets[0], 0, 0, nullptr, 0);
    std::cout << '\n';
  }
}
