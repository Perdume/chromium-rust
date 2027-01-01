#!/bin/sh
# Compare name priority and enumeration in standard HTMLCollections.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source="$ref/third_party/blink/renderer/core/html/html_collection.cc"
sed -n '/^Element\* HTMLCollection::namedItem(/,/^}/p
        /^void HTMLCollection::SupportedPropertyNames(/,/^}/p
        /^void HTMLCollection::UpdateIdNameCache(/,/^}/p' "$source" >"$tmp/collection.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/collections-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_COLLECTION_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::lists::blink_collections -- --exact --ignored --nocapture
