// Adapter for Blink's unmodified cache population, lookup, and enumeration.
// Represent a regular HTMLCollection with three elements in tree order.
#include <cstdio>
#include <map>
#include <set>
#include <string>
#include <vector>

using AtomicString = std::string;
using String = std::string;
template <class T> using Vector = std::vector<T>;
template <class T> struct HashSet {
  struct AddResult { bool is_new_entry; };
  std::set<T> seen;
  AddResult insert(const T& key) { return {seen.insert(key).second}; }
};
struct Element {
  bool html;
  String id, name;
  const String& GetIdAttribute() const { return id; }
  const String& GetNameAttribute() const { return name; }
};
using HTMLElement = Element;
template <class T> T* DynamicTo(Element* e) { return e->html ? e : nullptr; }
struct Member {
  Element* value;
  Element* Get() const { return value; }
};
struct NamedItemCache {
  using Hits = Vector<Member>;
  std::map<String, Hits> ids, names;
  void AddElementWithId(const String& k, Element* e) { ids[k].push_back({e}); }
  void AddElementWithName(const String& k, Element* e) { names[k].push_back({e}); }
  const Hits* GetElementsById(const String& k) const {
    return ids.contains(k) ? &ids.at(k) : nullptr;
  }
  const Hits* GetElementsByName(const String& k) const {
    return names.contains(k) ? &names.at(k) : nullptr;
  }
};
enum Kind { kOrdinary, kDocAll };
struct HTMLCollection {
  mutable Element nodes[3];
  mutable NamedItemCache cache;
  mutable bool valid = false;
  unsigned length() const { return 3; }
  Element* item(unsigned i) const { return &nodes[i]; }
  Kind GetType() const { return kOrdinary; }
  bool NameShouldBeVisibleInDocumentAll(const Element&) const { return false; }
  bool HasValidIdNameCache() const { return valid; }
  const NamedItemCache& GetNamedItemCache() const { return cache; }
  void SetNamedItemCache(NamedItemCache*) const { valid = true; }
  template <class T> T* MakeGarbageCollected() const { return &cache; }
  void UpdateIdNameCache() const;
  Element* namedItem(const AtomicString&) const;
  void SupportedPropertyNames(Vector<String>&);
};
#include "collection.inc"

int main() {
  const String keys[] = {"", "a", "b", "c"};
  for (unsigned mask = 0; mask < 32768; ++mask) {
    HTMLCollection list;
    unsigned bits = mask;
    for (auto& e : list.nodes) {
      e = {bool(bits & 16), keys[bits & 3], keys[(bits >> 2) & 3]};
      bits >>= 5;
    }
    for (const auto& key : keys) {
      auto* result = list.namedItem(key);
      std::putchar(result ? result - list.nodes + 1 : 0);
    }
    Vector<String> names;
    list.SupportedPropertyNames(names);
    for (const auto& name : names) std::putchar(name.at(0));
    std::putchar(0);
  }
  return std::ferror(stdout) ? 1 : 0;
}
