#!/bin/sh
# Compile Blink's condition loop and ternary operators with pre-parsed
# operands. Also replay the full-rule and window cases from its unit tests.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css/parser/css_supports_parser"
sed -n '/^  enum class Result {/,/^  };/p' "$css.h" >"$tmp/result.inc"
sed -n '/^inline CSSSupportsParser::Result operator/,/^}/p' "$css.h" >"$tmp/ops.inc"
sed -n '43,/^}/p' "$css.cc" >"$tmp/condition.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/supports-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
python3 - "$css"_test.cc >> "$tmp/vectors" <<'PY'
import pathlib, re, sys
tests = pathlib.Path(sys.argv[1]).read_text()
cases = re.findall(r'EXPECT_EQ\(\s*Result::k(\w+),\s*(AtSupports|WindowCSSSupports)\("([^"]*)"\)\);', tests)
assert len(cases) == 21
for outcome, kind, text in cases:
    mode = 'w' if kind == 'WindowCSSSupports' else 'r'
    print(mode + str(int(outcome == 'Supported')), text)
PY
cd "$here/.."
BLINK_SUPPORTS_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    blink::supports::tests::blink_conditions -- --exact --ignored --nocapture
