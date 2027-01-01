#!/bin/sh
# Standalone Blink traversal comparison. The Rust browser never links this code.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dir="$ref/third_party/blink/renderer/core/dom/events"
{
    sed -n '/^bool RegisteredEventListener::ShouldFire(/,/^}/p' "$dir/registered_event_listener.cc"
    sed -n '/^inline EventDispatchContinuation EventDispatcher::DispatchEventAtCapturing()/,/^}/p
            /^inline void EventDispatcher::DispatchEventAtBubbling()/,/^}/p' "$dir/event_dispatcher.cc"
} >"$tmp/dispatch.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/events-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
BLINK_EVENT_VECTORS="$tmp/vectors" cargo test --locked --manifest-path script/Cargo.toml \
    events::tests::compare_event_paths -- --exact --ignored --nocapture
