#!/bin/sh
# Run Blink SerializeIdentifier over UTF-16 inputs.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^static void SerializeCharacter(/,/^void SerializeString(/{ /^void SerializeString(/!p; }' \
    "$ref/third_party/blink/renderer/core/css/css_markup.cc" >"$tmp/escape.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/escape-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_ESCAPE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    css::blink_escape -- --exact --ignored --nocapture
