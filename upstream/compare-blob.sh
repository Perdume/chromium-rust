#!/bin/sh
# Only the standalone comparison compiles C++. No browser is involved.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '
/^bool IsValidBlobType(/,/^}/p
/^void Blob::ClampSliceOffsets(/,/^}/p
/^String Blob::NormalizeType(/,/^}/p
' "$ref/third_party/blink/renderer/core/fileapi/blob.cc" >"$tmp/blob.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/blob-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_BLOB_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    blob::data::tests::blink_slice_and_type -- --exact --ignored --nocapture
