#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^const int kRestrictedPorts\[\] = {/,/^};/p' "$ref/net/base/port_util.cc" >"$tmp/ports.inc"
cat >"$tmp/ports.cc" <<'CPP'
#include <algorithm>
#include <iterator>
#include <cstdio>
#include "ports.inc"
int main() {
    for (int i = 0; i < 65536; ++i)
        std::putchar(std::ranges::find(kRestrictedPorts, i) == std::end(kRestrictedPorts));
}
CPP
c++ -std=c++20 -O2 "$tmp/ports.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_PORTS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::fetch::tests::chromium_ports -- --exact --ignored --nocapture
