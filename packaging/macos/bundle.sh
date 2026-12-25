#!/bin/sh
# Builds Oriel for macOS and puts it into an application bundle, target/Oriel.app.
#
#   packaging/macos/bundle.sh          for every Mac, with a disk image in target/dist
#   packaging/macos/bundle.sh quick    for this Mac only, without a disk image
#
# The bundle is signed for nobody in particular. ORIEL_IDENTITY names another identity.
set -eu
cd "$(dirname "$0")/../.."

if [ "${1:-}" = quick ]; then
    kinds="$(uname -m)"
else
    kinds="arm64 x86_64"
fi
export MACOSX_DEPLOYMENT_TARGET=14.0
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
app=target/Oriel.app
work=target/bundle
rm -rf "$app" "$work"

for kind in $kinds; do
    target="$(echo "$kind" | sed 's/arm64/aarch64/')-apple-darwin"
    cargo build --release --locked --target "$target" -p oriel -p oriel-nowplaying
    mkdir -p "$work/$kind"
    cp "target/$target/release/oriel" "target/$target/release/liboriel_nowplaying.dylib" "$work/$kind"
    # Older systems do not have what it translates with. There, it says so.
    swiftc -parse-as-library -O -target "$kind-apple-macos$MACOSX_DEPLOYMENT_TARGET" \
        -Xlinker -weak_framework -Xlinker Translation \
        helpers/translate.swift -o "$work/$kind/oriel-translate"
done

# Makes one file for all of them and signs it.
place() {
    mkdir -p "$app/Contents/$2"
    lipo -create "$work"/*/"$1" -output "$app/Contents/$2/$1"
    codesign --force --sign "${ORIEL_IDENTITY:--}" "$app/Contents/$2/$1"
}
place liboriel_nowplaying.dylib Frameworks
place oriel-translate Helpers
place oriel MacOS
mkdir -p "$app/Contents/Resources"
cp packaging/macos/oriel.icns "$app/Contents/Resources/"
sed "s/VERSION/$version/" packaging/macos/Info.plist > "$app/Contents/Info.plist"
codesign --force --sign "${ORIEL_IDENTITY:--}" "$app"
codesign --verify --deep --strict "$app"
# Whatever cannot even say its version is not worth shipping.
test "$("$app/Contents/MacOS/oriel" version)" = "Oriel $version"
echo "$app"

[ "${1:-}" = quick ] && exit
mkdir -p target/dist "$work/image"
cp -R "$app" "$work/image/"
ln -s /Applications "$work/image/Applications"
image="target/dist/Oriel-$version-macos.dmg"
hdiutil create -quiet -volname Oriel -srcfolder "$work/image" -format ULFO -ov "$image"
echo "$image"
