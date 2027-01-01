// Minimal fixture types for Blink's observe and ShouldReceiveMutationFrom.
// No DOM implementation or test executable is linked into chromium-rust.
#include <cassert>
#include <iostream>
#include <set>
#include <string>
#include <vector>
#include "mutation_observer_options.h"
#define DCHECK(expr) assert(expr)
using namespace blink;
using AtomicString = std::string;
template<class T> struct HashSet : std::set<T> {
    bool Contains(const T& key) const { return this->contains(key); }
};
struct QualifiedName {
    std::string name;
    bool namespaced;
    const QualifiedName& NamespaceURI() const { return *this; }
    bool IsNull() const { return !namespaced; }
    const std::string& LocalName() const { return name; }
};
struct ExceptionState {
    bool error = false;
    void ThrowTypeError(const char*) { error = true; }
};
struct MutationObserverInit {
    // Nullable booleans use absent, false and true. Filters use absent,
    // empty and a single matching local name, in that order.
    int attr, old_attr, data, old_data, filter, child, sub;
    bool hasAttributes() const { return attr; }
    bool attributes() const { return attr == 2; }
    bool hasAttributeOldValue() const { return old_attr; }
    bool attributeOldValue() const { return old_attr == 2; }
    bool hasCharacterData() const { return data; }
    bool characterData() const { return data == 2; }
    bool hasCharacterDataOldValue() const { return old_data; }
    bool characterDataOldValue() const { return old_data == 2; }
    bool hasAttributeFilter() const { return filter; }
    std::vector<std::string> attributeFilter() const {
        if (filter == 2) return {"class"};
        return {};
    }
    bool childList() const { return child; }
    bool subtree() const { return sub; }
};
struct Node;
struct MutationObserver {
#include "flags.inc"
    void observe(Node*, const MutationObserverInit*, ExceptionState&);
};
struct MutationObserverRegistration {
    Node* registration_node_;
    MutationObserverOptions options_;
    HashSet<AtomicString> attribute_filter_;
    bool IsSubtree() const { return options_ & MutationObserver::kSubtree; }
    bool ShouldReceiveMutationFrom(Node&, MutationType, const QualifiedName*) const;
};
struct Node {
    MutationObserverRegistration reg{};
    void RegisterMutationObserver(MutationObserver&, MutationObserverOptions opts,
                                  const HashSet<AtomicString>& filter) {
        reg = {this, opts, filter};
    }
};
#include "observe.inc"
int main() {
    for (int i=0; i<972; ++i) {
        MutationObserverInit init{i%3, i/3%3, i/9%3, i/27%3, i/81%3, i/243%2, i/486};
        MutationObserver observer;
        ExceptionState state;
        Node target, descendant;
        observer.observe(&target, &init, state);
        if (state.error) {
            std::cout << "error\n";
            continue;
        }
        for (Node* n : {&target, &descendant}) {
            const auto& r = target.reg;
            auto test = [&](MutationType type, const QualifiedName* key, int old) {
                bool match = r.ShouldReceiveMutationFrom(*n, type, key);
                std::cout << (match ? (r.options_ & old ? 2 : 1) : 0);
            };
            test(kMutationTypeChildList, nullptr, 0);
            test(kMutationTypeCharacterData, nullptr, MutationObserver::kCharacterDataOldValue);
            for (const QualifiedName& key : {QualifiedName{"class",false},
                    QualifiedName{"id",false}, QualifiedName{"class",true}}) {
                test(kMutationTypeAttributes, &key, MutationObserver::kAttributeOldValue);
            }
        }
        std::cout << '\n';
    }
}
