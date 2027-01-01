#!/bin/sh
# Check Blink readiness before and after a simulated layout pass.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
css="$ref/third_party/blink/renderer/core/css"
sed -n '/^bool FontFaceSet::ShouldSignalReady()/,/^}/p' "$css/font_face_set.cc" >"$tmp/ready.inc"
sed -n '/^void FontFaceSetDocument::FireDoneEventIfPossible()/,/^}/p' \
    "$css/font_face_set_document.cc" >>"$tmp/ready.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/font-ready-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_FONT_READY_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::set::blink_ready -- --exact --ignored --nocapture
