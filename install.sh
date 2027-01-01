#!/bin/sh
# Optional, per-user desktop menu entry. Does not change the default browser.
set -eu
cd "$(dirname "$0")"
source_bin=./chromium-rust
if [ ! -x "$source_bin" ]; then
    cargo build --release --locked
    source_bin=target/release/chromium-rust
fi
bin="$HOME/.local/bin/chromium-rust"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
case "$bin" in
    *'"'*|*'%'*|*'$'*|*'\'*|*'`'*|*'
'*) echo "Unsupported character in install path" >&2; exit 1 ;;
esac
install -Dm755 "$source_bin" "$bin"
install -Dm644 ui/icon.svg "$data/icons/hicolor/scalable/apps/chromium-rust.svg"
mkdir -p "$data/applications"
cat > "$data/applications/chromium-rust.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Chromium Rust
GenericName=Web Browser
GenericName[ko]=웹 브라우저
Exec="$bin" --profile default -- %U
Icon=chromium-rust
Terminal=false
StartupWMClass=Chromium-rust
Categories=Network;WebBrowser;
MimeType=x-scheme-handler/http;x-scheme-handler/https;
Actions=NewWindow;Temporary;

[Desktop Action NewWindow]
Name=New window
Name[ko]=새 창
Exec="$bin" --new-window --home

[Desktop Action Temporary]
Name=Temporary profile
Name[ko]=임시 프로필
Exec="$bin" --temporary
EOF
echo "$bin"
