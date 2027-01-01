// Fixture for the pinned ModuleTreeLinker::FindFirstParseError function.
// Each module has an integer URL. All fetches succeed, two records have
// different syntax errors. Resolution, parsing and fetching are stubbed.
#include <array>
#include <cassert>
#include <iostream>
#include <random>
#include <set>
#include <vector>

#define DCHECK(expr) assert(expr)
struct Check {
    explicit Check(bool value) { assert(value); }
    const Check& operator<<(const char*) const { return *this; }
};
#define CHECK(expr) Check{static_cast<bool>(expr)}
#define CHECK_NE(left, right) assert((left) != (right))
template<class T> using Vector = std::vector<T>;
template<class T> using Member = T*;
template<class T> struct HeapHashSet : std::set<T> {
    bool Contains(const T& value) const { return this->contains(value); }
};
struct ScriptValue {
    int error = -1;
    bool IsEmpty() const { return error < 0; }
};
struct ModuleRequest { int specifier; };
enum class ModuleType { kJavaScript, kInvalid };
struct KURL {
    int id;
    bool IsValid() const { return id >= 0 && id < 6; }
};
struct ModuleScript {
    Vector<ModuleRequest> requests;
    ScriptValue error;
    bool HasEmptyRecord() const { return !error.IsEmpty(); }
    ScriptValue CreateParseError() const { return error; }
    auto GetModuleRecordRequests() const { return requests; }
    KURL ResolveModuleSpecifier(int spec) const { return {spec}; }
};
struct Modulator {
    std::array<ModuleScript, 6> records;
    ModuleType ModuleTypeFromRequest(ModuleRequest) const { return ModuleType::kJavaScript; }
    const ModuleScript* GetFetchedModuleScript(KURL url, ModuleType) const {
        return &records.at(url.id);
    }
};
struct ModuleTreeLinker {
    Modulator* modulator_;
    ScriptValue FindFirstParseError(const ModuleScript*, HeapHashSet<Member<const ModuleScript>>*) const;
};
#include "first-error.inc"

int main() {
    std::mt19937 rng(156);
    for (int i = 0; i < 512; ++i) {
        Modulator map;
        ModuleTreeLinker linker{&map};
        for (int id = 0; id < 4; ++id) {
            for (int k = 0; k < 2; ++k) {
                int target = static_cast<int>(rng() % 6);
                std::cout << target << ' ';
                map.records[id].requests.push_back({target});
            }
        }
        map.records[4].error = {4};
        map.records[5].error = {5};
        for (int id = 0; id < 4; ++id) {
            HeapHashSet<Member<const ModuleScript>> seen;
            auto first = linker.FindFirstParseError(&map.records[id], &seen);
            std::cout << first.error << (id == 3 ? '\n' : ' ');
        }
    }
}
