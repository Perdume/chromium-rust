// Test adapter for css_numeric_value_type.{h,cc}. Only the storage and
// assertion macros are replaced. Operations come from the pinned tree.
#include <algorithm>
#include <array>
#include <cassert>
#include <functional>
#include <iostream>
#include <vector>

namespace blink {
#define CORE_EXPORT
#define DCHECK_NE(a,b) assert((a) != (b))
#define DCHECK_LT(a,b) assert((a) < (b))
#define DCHECK_EQ(a,b) assert((a) == (b))
#define NOTREACHED() std::abort()
template <class T, unsigned N>
struct Vector : std::array<T, N> {
    void Fill(T value, unsigned n) { assert(n == N); this->fill(value); }
};
#include "dimensions.inc"
}  // namespace blink

int main() {
    using Type = blink::CSSNumericValueType;
    using Unit = blink::CSSPrimitiveValue::UnitType;
    std::vector<Type> inputs{Type()};
    bool error = false;
    for (auto unit : {Unit::kPixels, Unit::kDegrees, Unit::kSeconds, Unit::kHertz,
                      Unit::kDotsPerPixel, Unit::kFlex, Unit::kPercentage}) {
        Type t(unit);
        inputs.push_back(t);
        inputs.push_back(Type::NegateExponents(t));
        inputs.push_back(Type::Multiply(t, t, error));
        assert(!error);
        inputs.push_back(Type::Multiply(t, Type(Unit::kSeconds), error));
        assert(!error);
        if (unit != Unit::kPercentage) {
            inputs.push_back(Type::Add(t, Type(Unit::kPercentage), error));
            assert(!error);
        }
    }
    std::cout << R"JS(<!doctype html><body><script>
const inputs = [CSS.number(1)];
for (const name of ['px','deg','s','hz','dppx','fr','percent']) {
    const t = new CSSUnitValue(1,name);
    inputs.push(t,new CSSMathInvert(t),new CSSMathProduct(t,t),new CSSMathProduct(t,CSS.s(1)));
    if (name !== 'percent') inputs.push(new CSSMathSum(t,CSS.percent(1)));
}
const names = ['length','angle','time','frequency','resolution','flex','percent'];
const expected = [
)JS";
    for (auto a : inputs) {
        for (auto b : inputs) {
            for (auto operation : {Type::Add, Type::Multiply}) {
                auto result = operation(a, b, error);
                if (error) {
                    std::cout << "null,";
                    continue;
                }
                std::cout << "'";
                for (unsigned i = 0; i < Type::kNumBaseTypes; ++i)
                    std::cout << result.Exponent(static_cast<Type::BaseType>(i)) << ',';
                std::cout << (result.HasPercentHint() ? int(result.PercentHint()) : -1) << "',";
            }
        }
    }
    std::cout << R"JS(];
let count = 0;
for (const a of inputs) for (const b of inputs) for (const Op of [CSSMathSum,CSSMathProduct]) {
    let value, actual = null;
    try { value = new Op(a,b); }
    catch (e) { if (!(e instanceof TypeError)) throw e; }
    if (value) {
        const type = value.type();
        const hint = type.percentHint === undefined ? -1 : names.indexOf(type.percentHint);
        if (hint === -1 && type.percentHint !== undefined) throw Error('Unknown percent hint');
        actual = [...names.map(n => type[n] ?? 0), hint].join(',');
    }
    if (actual !== expected[count]) throw Error([a,b,Op.name,actual,expected[count]].join(' '));
    ++count;
}
document.title = count + ' CSS numeric types matched';
</script>)JS";
}
