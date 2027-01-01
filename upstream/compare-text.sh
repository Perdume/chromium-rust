#!/bin/sh
# Build a test-only oracle for Blink's default horizontal font metrics.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/html/canvas/text_metrics.cc"
sed -n '/^constexpr int kHangingAsPercentOfAscent/p
        /^float TextMetrics::GetFontBaseline(/,/^}/p' "$src" >"$tmp/baseline.inc"
sed -n '/^  text_align_dx_ = 0.0f;/,/^  ctx_text_baseline_ = baseline;/p' "$src" >"$tmp/align.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/text-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_TEXT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::text::blink_metrics -- --exact --ignored --nocapture
