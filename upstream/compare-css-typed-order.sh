#!/bin/sh
# Check typed-map iteration against the pinned Blink comparator on the
# longhands exposed by the Rust renderer and a set of custom properties.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source="$ref/third_party/blink/renderer/core/css/cssom/computed_style_property_map.cc"
sed -n '/^bool ComputedStylePropertyMap::ComparePropertyNames(/,/^}/p' "$source" > "$tmp/order.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/css-typed-order-reference.cc" -o "$tmp/reference"
if [ -z "${CHROMIUM_RUST_TEST_BIN:-}" ]; then
    "$here/../build.sh"
    CHROMIUM_RUST_TEST_BIN="$here/../target/release/chromium-rust"
fi
cat > "$tmp/order.html" <<'HTML'
<!doctype html><meta charset="utf-8"><title>Style order</title>
<div id="sample" style="--z:1;--a:2;--A:3;--aa:4;--💩:5;--豈:6;--각:7;--α:8;---abc:9;"></div>
<script>
const target = document.getElementById("sample");
const declared = [...getComputedStyle(target)];
const typed = [...target.computedStyleMap().keys()];
document.body.textContent = JSON.stringify([declared, typed]);
</script>
HTML
PATH="" "$CHROMIUM_RUST_TEST_BIN" --headless --file "$tmp/order.html" --virtual-time-budget=0 > "$tmp/keys"
python3 - "$tmp" <<'PY'
import json, pathlib, subprocess, sys
root = pathlib.Path(sys.argv[1])
names, actual = json.loads((root / 'keys').read_text(encoding='utf-8').split('\n',1)[1])
assert len(names) >= 300 and len(set(names)) == len(names)
assert set(names) == set(actual)
assert {'--A','--a','--각','--α','--💩','--豈','---abc','--aa','--z'} <= set(names)
assert any(s.startswith('-webkit-') for s in names)
data = ''.join(s.encode('utf-16-be').hex() + '\n' for s in names)
indices = subprocess.check_output([root / 'reference'], input=data, text=True)
expected = [names[int(i)] for i in indices.split()]
assert expected == actual, list(zip(expected,actual))[:10]
print(len(actual),'computed style names matched')
PY
