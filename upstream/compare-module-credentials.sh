#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/third_party/blink/renderer"
sed -n '/^enum CrossOriginAttributeValue {/,/^};/p' \
    "$src/platform/loader/fetch/cross_origin_attribute_value.h" >"$tmp/attribute.inc"
sed -n '/^CrossOriginAttributeValue GetCrossOriginAttributeValue(/,/^}/p' \
    "$src/core/html/cross_origin_attribute.cc" >>"$tmp/attribute.inc"
sed -n '/^network::mojom::CredentialsMode ScriptLoader::ModuleScriptCredentialsMode(/,/^}/p' \
    "$src/core/script/script_loader.cc" >"$tmp/credentials.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/module-credentials-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_MODULE_CREDENTIALS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    --bin chromium-rust-js modules::tests::module_credentials -- --exact --ignored --nocapture
