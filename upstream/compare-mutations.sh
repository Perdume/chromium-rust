#!/bin/sh
# Compile the pinned Blink functions in an isolated reference program.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?run fetch.sh and supply the reference directory}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir="$ref/third_party/blink/renderer/core/dom"
sed -n '/^  enum ObservationFlags /p; /^  enum DeliveryFlags {/,/^  };/p' "$dir/mutation_observer.h" > "$tmp/flags.inc"
{
    sed -n '/^void MutationObserver::observe(/,/^}/p' "$dir/mutation_observer.cc"
    sed -n '/^bool MutationObserverRegistration::ShouldReceiveMutationFrom(/,/^}/p' "$dir/mutation_observer_registration.cc"
} > "$tmp/observe.inc"
c++ -std=c++20 -O2 -I"$tmp" -I"$dir" "$here/mutations-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_MUTATION_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::dom::mutations::compare_registration -- --exact --ignored --nocapture
