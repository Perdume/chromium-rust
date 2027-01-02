#!/bin/sh
# Test-only adapter for Blink's built-in host names and Node roots.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dom="$ref/third_party/blink/renderer/core/dom"
sed -n '/^bool IsValidShadowHostName(/,/^}/p' "$dom/element.cc" >"$tmp/blink.inc"
for name in 'Node& Node::TreeRoot' 'Node& Node::ShadowIncludingRoot' 'Node\* Node::getRootNode'; do
    sed -n "/^$name(/,/^}/p" "$dom/node.cc" >>"$tmp/blink.inc"
done
# Generate HTML tag constants for the original name set and feed all
# built-in WPT HTML names in both lowercase and uppercase.
python3 - "$tmp" "$ref/third_party/blink/web_tests/external/wpt/html/resources/common.js" <<'PY'
from pathlib import Path
import re, sys
tmp = Path(sys.argv[1])
tags = re.findall(r'html_names::k(\w+)Tag\.LocalName', (tmp/'blink.inc').read_text())
assert len(tags) == 18
(tmp/'tags.inc').write_text(''.join('Tag k%sTag{"%s"};\n' % (s, s.lower()) for s in tags))
names = re.findall(r"'([a-z0-9]+)'", Path(sys.argv[2]).read_text().split('];')[0])
assert len(names) >= 110
(tmp/'names').write_text(''.join(n+'\n'+n.upper()+'\n' for n in names))
PY
c++ -std=c++20 -O2 -I"$tmp" "$here/shadow-reference.cc" -o "$tmp/reference"
"$tmp/reference" <"$tmp/names" >"$tmp/vectors"
cd "$here/.."
BLINK_SHADOW_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::shadow::blink_shadow -- --exact --ignored --nocapture
