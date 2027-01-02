// Only supplies the string and property-name interfaces required by
// ComputedStylePropertyMap::ComparePropertyNames. No Blink runtime linkage.
#include <algorithm>
#include <iostream>
#include <numeric>
#include <string>
#include <vector>

struct AtomicString {
    std::u16string units;
    bool starts_with(const char* prefix) const {
        return units.starts_with(std::u16string(prefix, prefix + std::char_traits<char>::length(prefix)));
    }
};
bool CodeUnitCompareLessThan(const AtomicString& a, const AtomicString& b) {
    return a.units < b.units;
}
struct CSSPropertyName {
    AtomicString value;
    const AtomicString& ToAtomicString() const { return value; }
};
struct ComputedStylePropertyMap {
    static bool ComparePropertyNames(const CSSPropertyName&, const CSSPropertyName&);
};
#include "order.inc"

int main() {
    std::vector<CSSPropertyName> names;
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.empty() || line.size() % 4) return 1;
        auto& name = names.emplace_back();
        for (size_t i = 0; i < line.size(); i += 4)
            name.value.units.push_back(static_cast<char16_t>(std::stoul(line.substr(i,4), nullptr, 16)));
    }
    std::vector<size_t> order(names.size());
    std::iota(order.begin(), order.end(), 0);
    std::sort(order.begin(), order.end(), [&](size_t i, size_t j) {
        return ComputedStylePropertyMap::ComparePropertyNames(names[i], names[j]);
    });
    for (auto i : order) std::cout << i << '\n';
}
