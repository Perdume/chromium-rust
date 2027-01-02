#!/bin/sh
# Compare both directions of Blink flat-tree traversal.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dom="$ref/third_party/blink/renderer/core/dom"
sed -n '/^Node\* FlatTreeTraversal::TraverseChild(/,/^}/p' "$dom/flat_tree_traversal.cc" >"$tmp/blink.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/flat-tree-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_FLAT_VECTORS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    script::tree::tests::blink_flat_tree -- --exact --ignored --nocapture
