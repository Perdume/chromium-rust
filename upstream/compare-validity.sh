#!/bin/sh
# Run Blink constraint checks for selects, including non-option list items.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
forms="$ref/third_party/blink/renderer/core/html/forms"
sed -n '/^bool HTMLSelectElement::HasPlaceholderLabelOption(/,/^}/p
        /^int HTMLSelectElement::selectedIndex(/,/^}/p
        /^bool HTMLSelectElement::ValueMissing(/,/^}/p
        /^String HTMLSelectElement::validationMessage(/,/^}/p' "$forms/html_select_element.cc" >"$tmp/validity.inc"
sed -n '/^bool ListedElement::CustomError(/,/^}/p
        /^bool ListedElement::Valid(/,/^}/p
        /^String ListedElement::CustomValidationMessage(/,/^}/p' "$forms/listed_element.cc" >>"$tmp/validity.inc"
sed -n '/^bool ValidityState::valueMissing(/,/^}/p
        /^bool ValidityState::customError(/,/^}/p
        /^bool ValidityState::valid(/,/^}/p' "$forms/validity_state.cc" >>"$tmp/validity.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/validity-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_VALIDITY_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::validity::blink_validity -- --exact --ignored --nocapture
