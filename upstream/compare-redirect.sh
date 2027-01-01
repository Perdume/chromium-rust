#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed -n '/^std::string ComputeMethodForRedirect(/,/^}/p' "$ref/net/url_request/redirect_info.cc" >"$tmp/redirect.inc"
cat >"$tmp/redirect.cc" <<'CPP'
#include <iostream>
#include <string>
#include "redirect.inc"
int main() {
    for (const auto method : {"GET", "HEAD", "POST", "PUT", "DELETE", "PATCH", "OPTIONS", "post", "Head", "CUSTOM"})
        for (int code = 100; code < 600; ++code)
            std::cout << method << ' ' << code << ' '
                      << ComputeMethodForRedirect(method, code) << '\n';
}
CPP
c++ -std=c++20 -O2 "$tmp/redirect.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_REDIRECTS="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::fetch::tests::chromium_redirects -- --exact --ignored --nocapture
