#!/bin/sh
# Compare DOMRectReadOnly signed edge computations, including NaN.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
geom="$ref/third_party/blink/renderer/core/geometry"
sed -n '/^  double top() const /,/^  double left() const /p' "$geom/dom_rect_read_only.h" >"$tmp/edges.inc"
c++ -std=c++20 -O2 -I"$tmp" -I"$geom" "$here/dom-rect-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_DOM_RECT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::geometry::blink_edges -- --exact --ignored --nocapture
