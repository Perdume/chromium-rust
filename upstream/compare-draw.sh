#!/bin/sh
# Build only a temporary reference with the pinned Blink and gfx geometry.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
blink="$ref/third_party/blink/renderer"
sed -n '/^bool RectF::Contains(const RectF& rect)/,/^}/p; /^void RectF::Intersect(/,/^}/p' \
    "$ref/ui/gfx/geometry/rect_f.cc" >"$tmp/geometry.inc"
sed -n '/^  static constexpr float kTrivial =/p; /^  static constexpr float clamp(/p' \
    "$ref/ui/gfx/geometry/size_f.h" >"$tmp/size.inc"
echo 'template <typename T>' >"$tmp/draw.inc"
sed -n '/^void CanvasRenderingContext::AdjustRectForCanvas(/,/^}/p' \
    "$blink/core/html/canvas/canvas_rendering_context.h" >>"$tmp/draw.inc"
sed -n '/^static inline void ClipRectsToImageRect(/,/^}/p' \
    "$blink/modules/canvas/canvas2d/canvas_2d_recorder_context.cc" >>"$tmp/draw.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/draw-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_DRAW_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::draw::blink_clip -- --exact --ignored --nocapture
