// Glue for the extracted Blink methods. Use ordinary UTF-16 strings and
// containers in place of WTF atom storage and GC. Both replacement operands
// are nonempty single ASCII letters, so validation always succeeds.
#include <cassert>
#include <cstdio>
#include <set>
#include <span>
#include <string>
#include <vector>

#define ALWAYS_INLINE inline
#define DCHECK assert
namespace base { using std::span; }
using wtf_size_t = size_t;
struct AtomicString : std::u16string {
  using std::u16string::u16string;
  explicit AtomicString(std::span<const char16_t> chars)
      : std::u16string(chars.begin(), chars.end()) {}
};
template <typename T> struct HashSet {
  std::set<T> keys;
  struct Result { bool is_new_entry; };
  Result insert(const T& s) { return {keys.insert(s).second}; }
};
struct SpaceSplitString {
  struct Data {
    std::vector<AtomicString> vector_;
    template <typename T>
    void CreateVector(const AtomicString&, std::span<const T>);
    size_t size() const { return vector_.size(); }
    const AtomicString& operator[](size_t i) const { return vector_[i]; }
    void Remove(size_t i) { vector_.erase(vector_.begin() + i); }
    void ReplaceAt(size_t i, const AtomicString& s) { vector_[i] = s; }
  };
};
struct ExceptionState {};
bool CheckEmptyToken(const AtomicString& s, ExceptionState&) {
  return !s.empty();
}
bool CheckTokenWithWhitespace(const AtomicString&, ExceptionState&) {
  return true;
}
struct DOMTokenList {
  SpaceSplitString::Data token_set_;
  bool updated = false;
  bool replace(const AtomicString&, const AtomicString&, ExceptionState&);
  void UpdateWithTokenSet(const SpaceSplitString::Data&) { updated = true; }
};
#include "classes.inc"

void word(unsigned value) {
  assert(value <= 65535);
  std::putchar(value & 255);
  std::putchar(value >> 8);
}
void emit(const SpaceSplitString::Data& data) {
  word(data.size());
  for (const auto& token : data.vector_) {
    word(token.size());
    for (auto c : token) word(c);
  }
}

int main() {
  for (unsigned i = 0; i < 65536; ++i) {
    // Cover every UTF-16 code unit plus both relative orders and duplicates.
    AtomicString input(i & 1 ? u"b a b\t" : u" a b a\f");
    input.push_back(char16_t(i));
    input.append(u"\nc\r\nd a ");
    DOMTokenList list;
    list.token_set_.CreateVector(input, std::span<const char16_t>(input));
    emit(list.token_set_);
    ExceptionState exception;
    bool changed = list.replace(AtomicString(1, u'a' + (i / 2) % 5),
                                AtomicString(1, u'a' + (i / 10) % 5), exception);
    assert(changed == list.updated);
    word(changed);
    emit(list.token_set_);
  }
  return std::ferror(stdout) ? 1 : 0;
}
