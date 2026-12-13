#!/usr/bin/env bash
# Build the Flatpak bundle from the release tarball packaging/bundle.sh leaves in dist/:
#
#   packaging/bundle.sh && packaging/flatpak/build.sh
#
# Writes dist/magiccraft-VERSION-ARCH.flatpak, which installs with
#   flatpak install --user magiccraft-VERSION-ARCH.flatpak
# Needs flatpak-builder, and the Freedesktop 26.08 runtime and SDK from Flathub:
#   flatpak install --user flathub org.freedesktop.Platform//26.08 org.freedesktop.Sdk//26.08
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
id=io.github.treeforjs.MagicCraft
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n1)"
arch="$(uname -m)"
tarball="$root/dist/magiccraft-$version-$arch-linux.tar.gz"
if [ ! -f "$tarball" ]; then
  echo "There's no $tarball: run packaging/bundle.sh first." >&2
  exit 1
fi

work="$root/target/flatpak"
rm -rf "$work"
mkdir -p "$work/src"
tar -xzf "$tarball" -C "$work/src" --strip-components=1
cp "$here/$id.yml" "$here/$id.metainfo.xml" "$work/"
# The release being built goes first in the app's release list.
if ! grep -q "release version=\"$version\"" "$work/$id.metainfo.xml"; then
  sed -i "s|<releases>|<releases>\n    <release version=\"$version\" date=\"$(date -u +%F)\"/>|" "$work/$id.metainfo.xml"
fi

flatpak-builder --force-clean --disable-rofiles-fuse --repo="$work/repo" "$work/build" "$work/$id.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$work/repo" "$root/dist/magiccraft-$version-$arch.flatpak" "$id"

(cd "$root/dist" && rm -f SHA256SUMS && sha256sum -- * > SHA256SUMS)
ls -l "$root/dist"
