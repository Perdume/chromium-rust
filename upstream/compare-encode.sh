#!/bin/sh
# Build the Chromium reference outside both Rust workspaces.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
platform="$ref/third_party/blink/renderer/platform"
enc="$platform/image-encoders"
sed -n '/^enum ImageEncodingMimeType {/,/^};/p' "$enc/image_encoder.h" >"$tmp/mime.inc"
sed -n '/^bool MIMETypeRegistry::IsSupportedImageMIMETypeForEncoding(/,/^}/p' \
    "$platform/network/mime/mime_type_registry.cc" >"$tmp/encode.inc"
sed -n '/^const ImageEncodingMimeType ImageEncoderUtils::kDefaultEncodingMimeType =/,/^SkColorInfo ImageEncoderUtils::GetColorInfoForEncoder(/{ /^SkColorInfo/!p; }' \
    "$enc/image_encoder_utils.cc" >>"$tmp/encode.inc"
sed -n '/^int ImageEncoder::ComputeJpegQuality(/,/^}/p' "$enc/image_encoder.cc" >>"$tmp/encode.inc"
c++ -std=c++20 -O2 -ffp-contract=off -I"$tmp" "$here/encode-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_ENCODE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::canvas::encode::blink_encode -- --exact --ignored --nocapture
