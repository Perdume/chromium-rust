#!/bin/sh
# Serialize style and grouping rules using Blink methods.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
sed -n '/^String CSSStyleRule::cssText() const {/,/^}/p' "$css/css_style_rule.cc" >"$tmp/blink.inc"
sed -n '/^void CSSGroupingRule::AppendCSSTextForItems(/,/^}/p' "$css/css_grouping_rule.cc" >>"$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/rules-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_RULE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::sheets::rules::blink_rule_text -- --exact --ignored --nocapture
