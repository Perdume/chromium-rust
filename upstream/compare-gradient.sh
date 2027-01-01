#!/bin/sh
# Run the original Blink stop ordering and scalar versions of Skia stages.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^static inline bool CompareStops(/,/^}/p
        /^void Gradient::AddColorStop(const Gradient::ColorStop/,/^}/p
        /^void Gradient::SortStopsIfNecessary()/,/^}/p' \
    "$ref/third_party/blink/renderer/platform/graphics/gradient.cc" > "$tmp/stops.inc"
sed -n '/^HIGHP_STAGE(xy_to_unit_angle,/,/^}/p
        /^HIGHP_STAGE(xy_to_radius,/,/^}/p
        /^HIGHP_STAGE(xy_to_2pt_conical_strip,/,/^}/p
        /^HIGHP_STAGE(gradient,/,/^}/p' \
    "$ref/third_party/skia/src/opts/SkRasterPipeline_opts.h" > "$tmp/stages.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/gradient-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
GRADIENT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::gradient::geometry::gradient_vectors -- --exact --ignored --nocapture
