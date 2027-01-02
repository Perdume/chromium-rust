#!/bin/sh
# Compare Blink form-data control contributions in document order.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
forms="$ref/third_party/blink/renderer/core/html/forms"
extract() {
    sed -n "/^$1(/,/^}/p" "$forms/$2.cc" >>"$tmp/entries.inc"
}
extract 'void HTMLSelectElement::AppendToFormData' html_select_element
extract 'void HTMLButtonElement::AppendToFormData' html_button_element
extract 'bool InputType::IsFormDataAppendable' input_type
extract 'void InputType::AppendToFormData' input_type
extract 'void BaseCheckableInputType::AppendToFormData' base_checkable_input_type
extract 'void HiddenInputType::AppendToFormData' hidden_input_type
extract 'void SubmitInputType::AppendToFormData' submit_input_type
extract 'bool ImageInputType::IsFormDataAppendable' image_input_type
extract 'void ImageInputType::AppendToFormData' image_input_type
c++ -std=c++20 -O2 -I"$tmp" "$here/entry-list-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_ENTRY_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::validity::submission::blink_entry_list -- --exact --ignored --nocapture
