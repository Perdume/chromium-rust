// Test adapter only. units.inc is extracted from the pinned Blink tree.
#include <cmath>
#include <iomanip>
#include <initializer_list>
#include <iostream>

namespace blink {
#include "units.inc"
using Unit = CSSPrimitiveValue::UnitType;
struct Entry {
    const char* name;
    Unit unit;
};

void group(std::initializer_list<Entry> units) {
    for (auto from : units) {
        for (auto to : units) {
            double factor = CSSPrimitiveValue::ConversionToCanonicalUnitsScaleFactor(from.unit) /
                            CSSPrimitiveValue::ConversionToCanonicalUnitsScaleFactor(to.unit);
            std::cout << "check('" << from.name << "','" << to.name << "'," << factor << ");\n";
        }
    }
}
}  // namespace blink

int main() {
    using blink::Unit;
    using blink::group;
    std::cout << std::setprecision(17) << R"JS(<!doctype html><body><script>
let count = 0;
function check(from, to, factor) {
    for (const value of [-1234.5, -1, 0, 0.125, 1, 50, 1e6]) {
        const actual = new CSSUnitValue(value, from).to(to);
        const expected = value * factor;
        if (actual.unit !== to || !Number.isFinite(actual.value) ||
            Math.abs(actual.value - expected) > 1e-12 * Math.max(1, Math.abs(expected))) {
            throw new Error([from, to, value, expected, actual.value].join(" "));
        }
        ++count;
    }
}
)JS";
    group({{"px", Unit::kPixels}, {"in", Unit::kInches}, {"cm", Unit::kCentimeters},
           {"mm", Unit::kMillimeters}, {"q", Unit::kQuarterMillimeters},
           {"pt", Unit::kPoints}, {"pc", Unit::kPicas}});
    group({{"deg", Unit::kDegrees}, {"grad", Unit::kGradians},
           {"rad", Unit::kRadians}, {"turn", Unit::kTurns}});
    group({{"ms", Unit::kMilliseconds}, {"s", Unit::kSeconds}});
    group({{"hz", Unit::kHertz}, {"khz", Unit::kKilohertz}});
    group({{"dpi", Unit::kDotsPerInch}, {"dpcm", Unit::kDotsPerCentimeter},
           {"dppx", Unit::kDotsPerPixel}, {"x", Unit::kX}});
    std::cout << "document.title = count + ' CSS unit conversions matched';</script>\n";
}
