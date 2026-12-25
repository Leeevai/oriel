#!/bin/sh
# Installs the latest release of Oriel on macOS or Linux, or brings it up to date.
#
#   curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
#
# On macOS it goes into /Applications, on Linux below ~/.local. Nothing here needs root.
# ORIEL_FROM names another place that has the files of a release.
set -eu

from="${ORIEL_FROM:-https://github.com/Leeevai/oriel/releases/latest/download}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

get() {
    curl --fail --silent --show-error --location --proto-redir =https --retry 3 \
        --output "$work/$1" "$from/$1"
}

fail() {
    echo "oriel: $1" >&2
    exit 1
}

case "$(uname -s)" in
Darwin) kind='macos\.dmg' ;;
Linux) kind="linux-$(uname -m)\.tar\.gz" ;;
*) fail "this script is for macOS and Linux" ;;
esac

# The list of checksums also says how the files of this release are called.
get SHA256SUMS
sum="$(grep "$kind\$" "$work/SHA256SUMS")" || fail "there is no release for this computer"
file="${sum##* }"
echo "Downloading $file"
get "$file"
cd "$work"
if command -v sha256sum > /dev/null; then
    echo "$sum" | sha256sum -c - > /dev/null || fail "$file is not what it should be"
else
    echo "$sum" | shasum -a 256 -c - > /dev/null || fail "$file is not what it should be"
fi

if [ "$(uname -s)" = Linux ]; then
    tar -xzf "$file"
    "./${file%.tar.gz}/install.sh"
    exit
fi

folder=/Applications
if [ ! -w "$folder" ]; then
    folder="$HOME/Applications"
    mkdir -p "$folder"
fi
app="$folder/Oriel.app"
mkdir image
hdiutil attach -quiet -nobrowse -readonly -mountpoint image "$file"
trap 'hdiutil detach -quiet "$work/image" || true; rm -rf "$work"' EXIT
if [ -d "$app" ]; then
    # The one that runs writes what has changed before it ends.
    "$app/Contents/MacOS/oriel" quit > /dev/null 2>&1 || true
    for _ in 1 2 3 4 5; do
        pgrep -qx oriel || break
        sleep 1
    done
    rm -rf "$app"
fi
ditto image/Oriel.app "$app"
open "$app"
echo "Oriel is in $folder. Point at the top of your screen."
