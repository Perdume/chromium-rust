// Adapter for unmodified NamedNodeMap and AttributeCollection name algorithms in Blink.
#include <algorithm>
#include <cstdio>
#include <set>
#include <string>
#include <vector>

using String = std::string;
using AtomicString = String;
template <class T> struct Vector : std::vector<T> {
  void ReserveInitialCapacity(size_t n) { this->reserve(n); }
  void UncheckedAppend(const T& item) { this->push_back(item); }
  bool Contains(const T& item) const {
    return std::find(this->begin(), this->end(), item) != this->end();
  }
};
struct Atom {
  String text;
  operator const String&() const { return text; }
  friend bool operator==(const String& s, const Atom& a) { return s == a.text; }
  bool ContainsNoAsciiUpper() const {
    return text.find_first_of("ABCDEFGHIJKLMNOPQRSTUVWXYZ") == String::npos;
  }
};
struct Attribute {
  Atom prefix, local;
  bool HasPrefix() const { return !prefix.text.empty(); }
  const Atom& Prefix() const { return prefix; }
  const Atom& LocalName() const { return local; }
  const Attribute& GetName() const { return *this; }
  String ToString() const {
    return prefix.text.empty() ? local.text : prefix.text + ":" + local.text;
  }
};
using StringView = std::string;
namespace AtomicStringTable { using WeakResult = String; }
#define DCHECK(expr) ((void)0)
template <typename Container, typename ContainerMemberType>
struct AttributeCollectionGeneric : Container {
  using iterator = const ContainerMemberType*;
  using Container::at;
  using Container::size;
  iterator FindHinted(const StringView&, AtomicStringTable::WeakResult) const;
  iterator FindWithPrefix(const StringView&) const;
};
using AttributeCollection = AttributeCollectionGeneric<Vector<Attribute>, Attribute>;
struct ExceptionState {};
struct HTMLDocument {};
template <class T> bool IsA(bool html) { return html; }
struct Element {
  bool html, doc;
  AttributeCollection attrs;
  bool IsHTMLElement() const { return html; }
  bool GetDocument() const { return doc; }
  const AttributeCollection& Attributes() const { return attrs; }
};
struct NamedNodeMap {
  Element* element_;
  void NamedPropertyEnumerator(Vector<String>&, ExceptionState&) const;
  bool NamedPropertyQuery(const AtomicString&, ExceptionState&) const;
};
#include "attributes.inc"

int main() {
  const Attribute names[] = {{{""},{"a"}}, {{""},{"A"}}, {{"p"},{"id"}},
    {{"P"},{"id"}}, {{"p"},{"Id"}}, {{""},{"é"}}, {{""},{"item"}}, {{""},{"0"}}};
  for (unsigned mask = 0; mask < 16384; ++mask) {
    Element element{bool(mask & 1), bool(mask & 2), {}};
    for (int shift = 2; shift < 14; shift += 3)
      element.attrs.push_back(names[(mask >> shift) & 7]);
    // A literal colon in a null-namespace name is not an XML prefix.
    if (element.attrs[1].ToString() == "p:id")
      element.attrs[1] = {{""}, {"p:id"}};
    NamedNodeMap list{&element};
    ExceptionState ex;
    Vector<String> result;
    list.NamedPropertyEnumerator(result, ex);
    // The binding exposes each property key once, in first occurrence order.
    std::set<String> seen;
    for (const auto& key : result)
      if (seen.insert(key).second) std::puts(key.c_str());
    std::puts("");
    for (const auto& name : names)
      std::putchar(list.NamedPropertyQuery(name.ToString(), ex) ? '1' : '0');
    std::putchar('\n');
    for (const auto& name : names) {
      String original = name.ToString(), hint = original;
      if (element.html && element.doc)
        for (char& c : hint) if ('A' <= c && c <= 'Z') c += 'a' - 'A';
      auto* found = element.attrs.FindHinted(original, hint);
      std::putchar(found ? '1' + (found - element.attrs.data()) : '0');
    }
    std::putchar('\n');
  }
  return std::ferror(stdout) ? 1 : 0;
}
