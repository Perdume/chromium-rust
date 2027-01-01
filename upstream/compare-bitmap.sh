#!/bin/sh
# Only the temporary differential reference executable uses C++.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
blink="$ref/third_party/blink/renderer"
sed -n '/^gfx::Rect NormalizedCropRect(/,/^}/p' "$blink/modules/canvas/imagebitmap/image_bitmap_factories.cc" >"$tmp/bitmap.inc"
sed -n '/^gfx::Size ParseDstSize(/,/^}/p' "$blink/core/imagebitmap/image_bitmap.cc" >>"$tmp/bitmap.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/bitmap-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_BITMAP_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::bitmap::pixels::blink_crop_resize -- --exact --ignored --nocapture
