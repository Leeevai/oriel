#!/bin/sh
# Installs Oriel from the archive that this file is in.
#
#   ./install.sh                     for you only, below ~/.local
#   sudo ./install.sh /usr/local     for everybody
#
# With "remove" in front of the folder, it takes everything away again. Packages set
# DESTDIR to the folder that stands for the root of the system.
set -eu

here="$(dirname "$0")"
remove=
if [ "${1:-}" = remove ]; then
    remove=yes
    shift
fi
prefix="${1:-$HOME/.local}"
case "$prefix" in
/*) ;;
*) prefix="$PWD/$prefix" ;;
esac
to="${DESTDIR:-}$prefix"
id=io.github.leeevai.Oriel

place() {
    if [ "$remove" ]; then
        rm -f "$to/$3"
    else
        install -D -m "$1" "$here/$2" "$to/$3"
    fi
}
place 755 oriel bin/oriel
place 644 $id.desktop share/applications/$id.desktop
place 644 oriel.png share/icons/hicolor/256x256/apps/$id.png

if [ "$remove" ]; then
    echo "Oriel is gone from $prefix."
    exit
fi
# Menus do not look for programs in every folder.
case "$prefix" in
/usr | /usr/local) program=oriel ;;
*[!A-Za-z0-9/._-]*) program="\"$prefix/bin/oriel\"" ;;
*) program="$prefix/bin/oriel" ;;
esac
escaped="$(printf '%s' "$program" | sed 's/[&|\\]/\\&/g')"
sed "s|^Exec=oriel|Exec=$escaped|" "$here/$id.desktop" > "$to/share/applications/$id.desktop"
echo "Oriel is in $prefix/bin. Start it from your applications, or with: $prefix/bin/oriel"
