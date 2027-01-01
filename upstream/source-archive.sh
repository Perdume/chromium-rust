#!/bin/sh
# The Debian orig archive includes DEPS components such as V8 and Skia.
# Debian excludes some generated files, tests, non-free code and large assets.
set -eu
mkdir -p "${1:?provide a destination directory}"
cd "$1"
file=chromium_156.0.8078.159.orig.tar.xz
sum=669e554c97fea3caa129f78bc327971594884e7d50f172d41cca39e6532ce4d6
if [ ! -e "$file" ]; then
    curl --fail --show-error --location --http1.1 --retry 3 -C - \
        "https://deb.debian.org/debian/pool/main/c/chromium/$file" -o "$file.part"
    printf '%s  %s\n' "$sum" "$file.part" | sha256sum -c -
    mv "$file.part" "$file"
fi
printf '%s  %s\n' "$sum" "$file" | sha256sum -c -
tar -xJf "$file" --no-same-owner --no-same-permissions --wildcards \
    '*.cc' '*.h' '*.cpp' '*.idl' '*.gn' '*LICENSE*' '*DEPS' '*chrome/VERSION'
