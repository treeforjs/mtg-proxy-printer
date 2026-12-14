#!/usr/bin/env bash
# Build the magiccraft-bin pacman package from the release tarball in DIST (default dist/),
# before the release is published, and put it beside the tarball:
#
#   packaging/bundle.sh && packaging/arch-bin/build.sh
#
# Writes DIST/magiccraft-bin-VERSION-1-x86_64.pkg.tar.zst, which installs with
#   sudo pacman -U magiccraft-bin-VERSION-1-x86_64.pkg.tar.zst
# Needs makepkg (pacman and base-devel). Run as root, as in a container, it builds as a
# user called builder, since makepkg won't run as root.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
dist="$(cd "${1:-$here/../../dist}" && pwd)"
tarball="$(ls "$dist"/magiccraft-*-x86_64-linux.tar.gz 2>/dev/null | head -n1 || true)"
if [ -z "$tarball" ]; then
  echo "There's no release tarball in $dist: run packaging/bundle.sh first." >&2
  exit 1
fi
version="$(basename "$tarball" | sed 's/^magiccraft-\(.*\)-x86_64-linux\.tar\.gz$/\1/')"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# makepkg takes the tarball from beside the PKGBUILD rather than downloading it.
cp "$here/PKGBUILD" "$tarball" "$work/"
sum="$(sha256sum "$tarball" | cut -d' ' -f1)"
sed -i -e "s/^pkgver=.*/pkgver=$version/" -e "s/^pkgrel=.*/pkgrel=1/" -e "s/^sha256sums=.*/sha256sums=('$sum')/" "$work/PKGBUILD"

# --nodeps: the package only copies files, so what it depends on needn't be installed here.
if [ "$(id -u)" = 0 ]; then
  id builder >/dev/null 2>&1 || useradd -m builder
  chown -R builder "$work"
  (cd "$work" && runuser -u builder -- makepkg --nodeps --noconfirm)
else
  (cd "$work" && makepkg --nodeps --noconfirm)
fi

cp "$work"/magiccraft-bin-*.pkg.tar.zst "$dist/"
(cd "$dist" && rm -f SHA256SUMS && sha256sum -- * > SHA256SUMS)
ls -l "$dist"
