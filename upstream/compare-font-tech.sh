#!/bin/sh
# Test-only Blink CSS font source oracle with synthetic, pre-tokenized arguments.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
src="$css/parser/at_rule_descriptor_parser.cc"
sed -n '/^CSSIdentifierValue\* ConsumeFontTechIdent(/,/^}/p
        /^CSSValueID FontFormatToId(/,/^}/p
        /^bool IsSupportedKeywordTech(/,/^}/p
        /^bool IsSupportedKeywordFormat(/,/^}/p' \
    "$css/properties/css_parsing_utils.cc" >"$tmp/predicates.inc"
sed -n '/^bool IsSupportedFontFormat(/,/^}/p' "$src" >"$tmp/format.inc"
sed -n '/^      \/\/ One or more tech args expected/,/^      } while (css_parsing_utils::ConsumeCommaIncludingWhitespace(stream));/p' \
    "$src" >"$tmp/tech.inc"
grep -q 'ConsumeFontTechIdent(stream)' "$tmp/tech.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/font-tech-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_TECH_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::css::blink_tech -- --exact --ignored --nocapture
