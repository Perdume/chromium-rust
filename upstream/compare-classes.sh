#!/bin/sh
# Exercise the pinned Blink ordered set parser and token replacement.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
core="$ref/third_party/blink/renderer/core"
{
    echo 'template <typename CharType>'
    sed -n '/^inline bool IsHTMLSpace(/,/^}/p' "$core/html/parser/html_parser_idioms.h"
    echo 'template <typename CharType>'
    sed -n '/^inline bool IsNotHTMLSpace(/,/^}/p' "$core/html/parser/html_parser_idioms.h"
    echo 'template <typename CharacterType>'
    sed -n '/^ALWAYS_INLINE void SpaceSplitString::Data::CreateVector(/,/^}/p' "$core/dom/space_split_string.cc"
    sed -n '/^bool DOMTokenList::replace(/,/^}/p' "$core/dom/dom_token_list.cc"
} >"$tmp/classes.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/classes-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_CLASS_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::tokens::blink_classes -- --exact --ignored --nocapture
