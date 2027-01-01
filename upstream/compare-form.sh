#!/bin/sh
# Only the standalone comparison compiles C++. No browser is involved.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '
/^inline void Append(Vector<char>/,/^}/p
/^inline void AppendPercentEncoded(/,/^}/p
/^void FormDataEncoder::AddKeyValuePairAsFormData(/,/^}/p
/^void FormDataEncoder::EncodeStringAsFormData(/,/^}/p
' "$ref/third_party/blink/renderer/platform/network/form_data_encoder.cc" >"$tmp/form.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/form-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_FORM_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    web_url::form::tests::blink_form_encoding -- --exact --ignored --nocapture
