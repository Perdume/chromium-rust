#!/bin/sh
# Compare Blink CSSOM attribute normalization before property lookup.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
sed -n '/^bool HasWebkitPrefix(/,/^}/p; /^CSSPropertyID ParseCSSPropertyID(/,/^}/p' "$css/css_style_declaration.cc" > "$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/cssom-reference.cc" -o "$tmp/reference"
python3 - "$css/css_properties.json5" > "$tmp/names" <<'PY'
import re, sys
from pathlib import Path
names = {"", "cssFloat", "border-rightColor", "webkit", "Webkit", "aB-c", "--X", "--x"}
for prop in re.findall(r'^      name: "([^"]+)"', Path(sys.argv[1]).read_text(), re.M):
    camel = re.sub(r'-([a-z])', lambda m: m[1].upper(), prop)
    names.update([prop, camel, camel[:1].lower() + camel[1:], camel[:1].upper() + camel[1:], prop + "-aB"])
for name in sorted(names):
    print(name)
PY
"$tmp/reference" < "$tmp/names" > "$tmp/vectors"
cd "$here/.."
BLINK_CSSOM_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::cssom::blink_property_names -- --exact --ignored --nocapture
