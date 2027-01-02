#!/bin/sh
# Run the pinned Blink name checks outside the browser process.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
ref=$(cd "${1:?provide a directory populated by fetch.sh}" && pwd)
(cd "$ref" && sha256sum --status -c "$here/SHA256SUMS")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
core="$ref/third_party/blink/renderer/core"
custom="$core/html/custom"
sed -n '/^  static bool IsValidName(const AtomicString\& name,$/,/^  }/p' \
    "$custom/custom_element.h" > "$tmp/valid.inc"
sed -n '/^bool CustomElement::IsHyphenatedSpecElementName/,/^}/p' "$custom/custom_element.cc" |
    sed -n 's/.*AtomicString("\([^"]*\)").*/u"\1",/p' > "$tmp/reserved.inc"
test "$(wc -l < "$tmp/reserved.inc")" -eq 8
sed -n '/^std::optional<CharType> ParseElementLocalName(/,/^}/p' \
    "$core/dom/document.cc" > "$tmp/local.inc"
c++ -std=c++20 -O2 -I"$tmp" "$here/custom-element-names-reference.cc" -o "$tmp/reference"
"$tmp/reference" > "$tmp/matrix.html"
if [ -z "${CHROMIUM_RUST_TEST_BIN:-}" ]; then
    "$here/../build.sh"
    CHROMIUM_RUST_TEST_BIN="$here/../target/release/chromium-rust"
fi
PATH="" "$CHROMIUM_RUST_TEST_BIN" --headless --file "$tmp/matrix.html" --virtual-time-budget=0 > "$tmp/result"
grep -x '414 custom element names matched' "$tmp/result"
