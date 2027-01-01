#!/bin/sh
# Optional differential test only. The application never links the C++ reference.
set -eu
dir=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide the directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum -c --status "$dir/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
header="$ref/third_party/skia/src/core/SkColorPriv.h"
cat >reference.cc <<'CPP'
#include <algorithm>
#include <cstdint>
#include <cstdio>
using SkPMColor = uint32_t;
using U8CPU = unsigned;
#define SkASSERT(x) ((void)0)
#define SkGetPackedA32(c) ((c)>>24)
CPP
sed -n '/^static inline unsigned SkAlpha255To256(/,/^}/p; /^static inline SkPMColor SkPMSrcOver(/,/^}/p' "$header" >>reference.cc
cat >>reference.cc <<'CPP'
int main() {
    uint32_t state=0x214abf29;
    auto next=[&](){state=1664525U*state+1013904223U; return state;};
    for (int i=0; i<1000000; ++i) {
        uint32_t s=next(), d=next(), result=SkPMSrcOver(s,d);
        for (int shift=0; shift<32;shift+=8) putchar((result>>shift)&255);
    }
}
CPP
cp "$dir/../src/skia.rs" .
cat >actual.rs <<'RS'
mod skia;
use std::io::Write;
fn main(){
    let mut state=0x214abf29u32;
    let mut next=||{
        state=state.wrapping_mul(1664525).wrapping_add(1013904223);
        state.to_le_bytes()
    };
    let mut out=std::io::BufWriter::new(std::io::stdout().lock());
    for _ in 0..1_000_000 {
        out.write_all(&skia::src_over(next(),next())).unwrap();
    }
    out.flush().unwrap();
}
RS
c++ -std=c++17 -O2 reference.cc -o reference
rustc --edition=2024 -O actual.rs -o actual
./reference >expected.bin
./actual >actual.bin
cmp expected.bin actual.bin
echo 'SkPMSrcOver: 1,000,000 matching pixels'
