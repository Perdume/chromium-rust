#!/bin/sh
# Compare Blink keyframe lookup and serialization after CSS parsing.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
sed -n '/^String StyleRuleKeyframe::CssText() const {/,/^}/p' "$css/style_rule_keyframe.cc" > "$tmp/blink.inc"
sed -n '/^int StyleRuleKeyframes::FindKeyframeIndex(/,/^}/p; /^String CSSKeyframesRule::cssText() const {/,/^}/p' "$css/css_keyframes_rule.cc" >> "$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/keyframes-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_KEYFRAME_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::sheets::rules::keyframes::blink_keyframes -- --exact --ignored --nocapture
