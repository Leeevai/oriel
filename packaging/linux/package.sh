#!/bin/sh
# Builds Oriel for the kind of computer this runs on. Two files go to target/dist: an
# archive for every distribution, and a package for Debian, Ubuntu and their relatives.
set -eu
cd "$(dirname "$0")/../.."

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
machine="$(uname -m)"
work=target/package
rm -rf "$work"
mkdir -p "$work" target/dist
cargo build --release --locked -p oriel

# Whatever cannot even say its version is not worth shipping.
check() {
    test "$("$1" version)" = "Oriel $version"
}

name="oriel-$version-linux-$machine"
mkdir "$work/$name"
cp target/release/oriel LICENSE README.md \
    packaging/linux/install.sh packaging/linux/*.desktop packaging/linux/oriel.png "$work/$name"
archive="target/dist/$name.tar.gz"
tar -C "$work" --owner=0 --group=0 -czf "$archive" "$name"
mkdir "$work/unpacked"
tar -C "$work/unpacked" -xzf "$archive"
check "$work/unpacked/$name/oriel"
echo "$archive"

root="$work/deb"
DESTDIR="$root" "$work/$name/install.sh" /usr > /dev/null
install -D -m 644 LICENSE "$root/usr/share/doc/oriel/copyright"
mkdir "$root/DEBIAN"
architecture="$(dpkg --print-architecture)"
# What it needs of the C library is what the newest function in it needs.
libc="$(objdump -T target/release/oriel | grep -o 'GLIBC_2\.[0-9]*' | sort -Vu | tail -1)"
cat > "$root/DEBIAN/control" << CONTROL
Package: oriel
Version: $version
Architecture: $architecture
Maintainer: Leeevai <Leeevai@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f 1)
Depends: libc6 (>= ${libc#GLIBC_}), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: curl
Section: utils
Priority: optional
Homepage: https://github.com/Leeevai/oriel
Description: Panel for music, files, copies and more at the top of the screen
 Oriel puts what plays, a history of what you copied, a shelf for files,
 statistics, timers, notes, a launcher and a calendar into a small shape at
 the top of the screen, which opens when you point at it.
CONTROL
package="target/dist/oriel_${version}_$architecture.deb"
dpkg-deb --root-owner-group --build "$root" "$package" > /dev/null
dpkg-deb --extract "$package" "$work/installed"
check "$work/installed/usr/bin/oriel"
echo "$package"
