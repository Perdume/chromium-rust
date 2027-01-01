#!/bin/sh
# OTS TTC framing and WOFF framing and inflation only. Stop before sfnt table sanitization.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ots="$ref/third_party/ots/src"
sed -n '/^namespace ots {$/,/^#define OTS_WARNING_MSG_HDR/{p; /^#define OTS_WARNING_MSG_HDR/q;}' "$ots/src/ots.cc" >"$tmp/woff.inc"
sed -n '/^bool ValidateVersionTag(/,/^}/p
        /^bool GetTableData(/,/^}/p' "$ots/src/ots.cc" >>"$tmp/woff.inc"
awk '/^bool ProcessGeneric\(/{n++} n==2{print} /^  std::map<uint32_t, ots::TableEntry> table_map;/{exit}' "$ots/src/ots.cc" >>"$tmp/woff.inc"
sed -n '/^bool ProcessTTF(/,/^}/p
        /^bool ProcessTTC(/,/^}/p
        /^bool ProcessWOFF(/,/^}/p' "$ots/src/ots.cc" >"$tmp/process.inc"
c++ -std=c++20 -O2 -I"$tmp" -I"$ots/src" -I"$ots/include" "$here/woff-reference.cc" -lz -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
OTS_WOFF_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::woff::tests::ots_vectors -- --exact --ignored --nocapture
"$tmp/reference" script/tests/collections/Ahem-first.ttc >"$tmp/collections"
OTS_TTC_VECTORS="$tmp/collections" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::fonts::collection::tests::ots_collections -- --exact --ignored --nocapture
