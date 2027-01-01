#!/bin/sh
# Use Blink's recursive import loop with stand-ins for the already
# evaluated media, availability, layer, and supports() conditions.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^  const HeapVector<Member<StyleRuleImport>>\& import_rules =/,/^  }$/p' \
    "$ref/third_party/blink/renderer/core/css/rule_set.cc" >"$tmp/imports.inc"
grep -q 'AddRulesFromSheet(' "$tmp/imports.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/imports-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_IMPORT_VECTORS="$tmp/vectors" cargo test --locked -p blink-media \
    sheets::tests::blink_import_order -- --exact --ignored --nocapture
