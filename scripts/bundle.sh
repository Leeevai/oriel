#!/bin/sh
# Builds Oriel and puts it into an application bundle for macOS.
#
#   scripts/bundle.sh            builds target/release and target/Oriel.app
#   scripts/bundle.sh debug      the same from target/debug
set -eu
cd "$(dirname "$0")/.."
profile="${1:-release}"
if [ "$profile" = release ]; then
    cargo build --release -p oriel -p oriel-nowplaying
else
    cargo build -p oriel -p oriel-nowplaying
fi
app="target/Oriel.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/oriel" "$app/Contents/MacOS/oriel"
cp "target/$profile/liboriel_nowplaying.dylib" "$app/Contents/Resources/"
version="$(grep -m1 '^version' Cargo.toml | sed 's/[^0-9.]//g')"
sed "s/VERSION/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
# Signing with a throwaway identity keeps the system from refusing to start it.
codesign --force --sign - "$app" >/dev/null 2>&1 || true
echo "$app"
