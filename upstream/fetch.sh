#!/bin/sh
# Recreate the reference subset outside the Rust build. No gclient or hooks.
set -eu
dir=$(cd "$(dirname "$0")" && pwd)
mkdir -p "${1:?provide a reference directory}"
cd "$1"
while read -r hash path; do
    case "$path" in
        third_party/ots/src/*) repo=khaledhosny/ots; rev=46bea9879127d0ff1c6601b078e2ce98e83fcd33; rel=${path#third_party/ots/src/} ;;
        third_party/dragonbox/src/*) repo=jk-jeon/dragonbox; rev=beeeef91cf6fef89a4d4ba5e95d47ca64ccb3a44; rel=${path#third_party/dragonbox/src/} ;;
        v8/*) repo=v8/v8; rev=4d0da82b9233131707db95a3a965a30e653f2688; rel=${path#v8/} ;;
        third_party/fast_float/src/*) repo=fastfloat/fast_float; rev=b0ab987b3dfdde13fa1915f65ef2a5c068d9208c; rel=${path#third_party/fast_float/src/} ;;
        third_party/skia/*) repo=google/skia; rev=964be38291b5e4b795b8e1f8c6dbefc3b6705117; rel=${path#third_party/skia/} ;;
        *) repo=chromium/chromium; rev=cabfd9f86d24cac5d80b14fe5922086df8517f4d; rel=$path ;;
    esac
    if ! printf '%s  %s\n' "$hash" "$path" | sha256sum -c --status - 2>/dev/null; then
        mkdir -p "$(dirname "$path")"
        curl --fail --show-error --silent --retry 3 --location \
            "https://raw.githubusercontent.com/$repo/$rev/$rel" -o "$path.part"
        printf '%s  %s\n' "$hash" "$path.part" | sha256sum -c --status -
        mv "$path.part" "$path"
    fi
done < "$dir/SHA256SUMS"
sha256sum -c "$dir/SHA256SUMS"
