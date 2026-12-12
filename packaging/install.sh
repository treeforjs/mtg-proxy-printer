#!/usr/bin/env bash
# Build and install MagicCraft for the current user.
#
#   packaging/install.sh             # into ~/.local, plus the udev rule (asks for sudo)
#   packaging/install.sh --no-udev   # skip the udev rule
#   PREFIX=/usr/local sudo -E packaging/install.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(dirname "$here")"
prefix="${PREFIX:-$HOME/.local}"
udev=1
for arg in "$@"; do
  case "$arg" in
    --no-udev) udev=0 ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

echo "Building (release)…"
cargo build --release --locked --manifest-path "$root/Cargo.toml"

echo "Installing into $prefix…"
install -Dm755 "$root/target/release/magiccraft" "$prefix/bin/magiccraft"
install -Dm644 "$here/magiccraft.desktop" "$prefix/share/applications/magiccraft.desktop"
install -Dm644 "$here/icons/magiccraft.svg" "$prefix/share/icons/hicolor/scalable/apps/magiccraft.svg"
install -Dm644 "$here/icons/magiccraft-256.png" "$prefix/share/icons/hicolor/256x256/apps/magiccraft.png"
install -Dm644 "$here/magiccraft.xml" "$prefix/share/mime/packages/magiccraft.xml"

# Earlier versions were called MTG Proxy Printer.
rm -f "$prefix/bin/mtg-proxy-printer" "$prefix/share/applications/mtg-proxy-printer.desktop" \
  "$prefix/share/icons/hicolor/scalable/apps/mtg-proxy-printer.svg" \
  "$prefix/share/icons/hicolor/256x256/apps/mtg-proxy-printer.png" "$prefix/share/mime/packages/mtg-proxy-printer.xml"

command -v update-mime-database >/dev/null && update-mime-database "$prefix/share/mime" || true
command -v update-desktop-database >/dev/null && update-desktop-database "$prefix/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" || true

if [ "$udev" = 1 ]; then
  echo "Installing the udev rule for Silhouette cutters (needs sudo)…"
  sudo install -Dm644 "$here/70-silhouette-cameo.rules" /etc/udev/rules.d/70-silhouette-cameo.rules
  sudo udevadm control --reload
  sudo udevadm trigger --subsystem-match=usb --attr-match=idVendor=0b4d || true
  echo "Unplug the cutter and plug it back in."
fi

case ":$PATH:" in
  *":$prefix/bin:"*) ;;
  *) echo "Note: $prefix/bin isn't on your PATH." ;;
esac
echo "Done. Start it from your app menu or run: magiccraft"
