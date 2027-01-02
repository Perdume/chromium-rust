#!/bin/sh
# Compare Blink's name enumeration and lookup before Web IDL prototype filtering.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
source="$ref/third_party/blink/renderer/core/dom/named_node_map.cc"
sed -n '/^void NamedNodeMap::NamedPropertyEnumerator(/,/^}/p
        /^bool NamedNodeMap::NamedPropertyQuery(/,/^}/p' "$source" >"$tmp/attributes.inc"
header="$ref/third_party/blink/renderer/core/dom/attribute_collection.h"
for method in FindHinted FindWithPrefix; do
    echo 'template <typename Container, typename ContainerMemberType>'
    echo 'typename AttributeCollectionGeneric<Container, ContainerMemberType>::iterator'
    sed -n "/^AttributeCollectionGeneric.*::${method}(/,/^}/p" "$header"
done >>"$tmp/attributes.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/attributes-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_ATTRIBUTE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::attributes::blink_attributes -- --exact --ignored --nocapture
