#!/bin/sh
# Run Blink's selection algorithms over three-option lists without a UI.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
forms="$ref/third_party/blink/renderer/core/html/forms"
sed -n '/^void HTMLSelectElement::ResetToDefaultSelection(/,/^}/p
        /^int HTMLSelectElement::selectedIndex(/,/^}/p
        /^void HTMLSelectElement::setSelectedIndex(/,/^}/p
        /^void HTMLSelectElement::OptionSelectionStateChanged(/,/^}/p
        /^void HTMLSelectElement::SelectOption(/,/^}/p
        /^void HTMLSelectElement::ResetImpl(/,/^}/p' "$forms/html_select_element.cc" >"$tmp/select.inc"
sed -n '/^bool HTMLOptionElement::Selected(/,/^}/p
        /^void HTMLOptionElement::SetSelected(/,/^}/p
        /^void HTMLOptionElement::setSelectedForBinding(/,/^}/p' "$forms/html_option_element.cc" >>"$tmp/select.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/select-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_SELECT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::select::blink_select -- --exact --ignored --nocapture
