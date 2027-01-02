#!/bin/sh
# Compare numeric document-timeline overall progress against the pinned Animation class.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer/core/animation/animation.cc"
sed -n '/^std::optional<double> Animation::overallProgress(/,/^}/p' "$src" > "$tmp/overall.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/overall-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/vectors"
cd "$here/.."
BLINK_OVERALL_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml --bin chromium-rust-js events::animations::overall::tests::blink_overall_progress -- --exact --ignored --nocapture
