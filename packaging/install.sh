#!/bin/sh
# Installs the latest release of Oriel on macOS or Linux, or brings it up to date.
#
#   curl -fsSL https://raw.githubusercontent.com/Leeevai/oriel/main/packaging/install.sh | sh
#
# On macOS it goes into /Applications, with a command `oriel` where the shell finds it, and
# on Linux below ~/.local. Nothing here needs root.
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

# Whether a file is a way to Oriel: a link to it, or what `add_command` writes.
leads_to_oriel() {
    case "$(readlink "$1" || true)" in
    */Oriel.app/Contents/MacOS/oriel) return 0 ;;
    esac
    grep -qs '/Oriel.app/Contents/MacOS/oriel" "\$@"$' "$1"
}

# Whether the shell looks for programs in a folder.
is_searched() {
    case ":$PATH:" in
    *":$1:"* | *":$1/:"*) return 0 ;;
    esac
    return 1
}

# Has terminals know `oriel`, the program in $1, and says where that is. Versions up to
# 0.2.2 do not find everything when a link leads to them, so this is a script.
add_command() {
    place="$(command -v oriel || true)"
    if [ -z "$place" ]; then
        place="$HOME/.local/bin/oriel"
        for folder in "$HOME/.local/bin" "$HOME/bin" /opt/homebrew/bin /usr/local/bin; do
            if is_searched "$folder" && [ -w "$folder" ]; then
                place="$folder/oriel"
                break
            fi
        done
    fi
    if [ -e "$place" ] || [ -L "$place" ]; then
        if ! leads_to_oriel "$place"; then
            echo "$place is something else, and stays. The command for Oriel is $1"
            return
        fi
    fi
    folder="${place%/*}"
    printf '#!/bin/sh\n# From the installer of Oriel.\nexec "%s" "$@"\n' "$1" > "$work/oriel"
    chmod 755 "$work/oriel"
    # Where only an administrator can write, a link that is there already does as well.
    if ! { mkdir -p "$folder" && mv -f "$work/oriel" "$place"; } 2> /dev/null &&
        [ ! -x "$place" ]; then
        echo "Nothing can be put into $folder. The command for Oriel is $1"
        return
    fi
    if is_searched "$folder"; then
        echo "In a terminal, the command is oriel. It is in $folder."
        return
    fi
    echo "The command for a terminal is $place."
    echo "To have it found as oriel in every new one, run this once:"
    case "${SHELL##*/}" in
    fish) echo "    fish_add_path $folder" ;;
    bash) echo "    echo 'export PATH=\"$folder:\$PATH\"' >> ~/.bash_profile" ;;
    *) echo "    echo 'export PATH=\"$folder:\$PATH\"' >> ~/.zprofile" ;;
    esac
}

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
add_command "$app/Contents/MacOS/oriel"
