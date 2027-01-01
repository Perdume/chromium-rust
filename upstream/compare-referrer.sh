#!/bin/sh
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
src="$ref/net/url_request"
sed -n '/^enum class ReferrerPolicy {/,/^};/p' "$src/referrer_policy.h" >"$tmp/policy.inc"
sed -n -e '/^GURL MaybeStripToOrigin(/,/^}/p' \
       -e '/^GURL URLRequestJob::ComputeReferrerForPolicy(/,/^}/p' \
       "$src/url_request_job.cc" >"$tmp/referrer.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/referrer-reference.cc" -o "$tmp/reference"
"$tmp/reference" >"$tmp/vectors"
cd "$here/.."
CHROMIUM_REFERRER="$tmp/vectors" cargo test --locked --bin chromium-rust \
    network::referrer::tests::chromium_referrer -- --exact --ignored --nocapture
