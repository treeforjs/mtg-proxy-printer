#!/usr/bin/env bash
# Build the release downloads into dist/: a .deb, and a tarball whose install.sh installs
# the prebuilt program without building anything. Needs cargo-deb (cargo install cargo-deb).
#
#   packaging/bundle.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)"
arch="$(uname -m)"
name="magiccraft-$version-$arch-linux"
dist="$root/dist"
rm -rf "$dist"
mkdir -p "$dist/$name"

cargo build --release --locked
cargo deb --no-build --output "$dist/"

install -m755 target/release/magiccraft "$dist/$name/"
if command -v strip >/dev/null; then strip "$dist/$name/magiccraft"; fi
cp packaging/install.sh packaging/magiccraft.desktop packaging/magiccraft.xml \
  packaging/70-silhouette-cameo.rules README.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE "$dist/$name/"
cp -r packaging/icons "$dist/$name/"
tar -C "$dist" -czf "$dist/$name.tar.gz" --owner=0 --group=0 "$name"
rm -rf "${dist:?}/$name"

(cd "$dist" && sha256sum -- * > SHA256SUMS)
ls -l "$dist"
