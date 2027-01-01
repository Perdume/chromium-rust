#!/bin/sh
# Extract just Blink's first-parse-error algorithm, outside the browser build.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^ScriptValue ModuleTreeLinker::FindFirstParseError(/,/^}/p' \
    "$ref/third_party/blink/renderer/core/loader/modulescript/module_tree_linker.cc" >"$tmp/first-error.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/modules-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_MODULE_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    modules::graph::tests::compare_first_parse_error -- --exact --ignored --nocapture
