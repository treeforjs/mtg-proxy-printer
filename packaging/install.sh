#!/usr/bin/env bash
# Install MagicCraft for the current user: the prebuilt program when this is a release
# download, or built from source in a clone of the repository.
#
#   ./install.sh                # into ~/.local, plus the udev rule (asks for sudo)
#   ./install.sh --no-udev      # skip the udev rule
#   ./install.sh --uninstall    # remove it again (and the udev rule, unless --no-udev)
#   PREFIX=/usr/local sudo -E ./install.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
prefix="${PREFIX:-$HOME/.local}"
udev=1
uninstall=0
for arg in "$@"; do
  case "$arg" in
    --no-udev) udev=0 ;;
    --uninstall) uninstall=1 ;;
    -h|--help) sed -n '2,9p' "$0"; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

rule=/etc/udev/rules.d/70-silhouette-cameo.rules
installed=(
  "bin/magiccraft"
  "share/applications/magiccraft.desktop"
  "share/icons/hicolor/scalable/apps/magiccraft.svg"
  "share/icons/hicolor/256x256/apps/magiccraft.png"
  "share/mime/packages/magiccraft.xml"
)
# Earlier versions were called MTG Proxy Printer.
renamed=(
  "bin/mtg-proxy-printer"
  "share/applications/mtg-proxy-printer.desktop"
  "share/icons/hicolor/scalable/apps/mtg-proxy-printer.svg"
  "share/icons/hicolor/256x256/apps/mtg-proxy-printer.png"
  "share/mime/packages/mtg-proxy-printer.xml"
)

refresh() {
  command -v update-mime-database >/dev/null && update-mime-database "$prefix/share/mime" || true
  command -v update-desktop-database >/dev/null && update-desktop-database "$prefix/share/applications" || true
  command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf "$prefix/share/icons/hicolor" || true
}

reload_udev() {
  sudo udevadm control --reload
  for vendor in 0b4d 3844; do
    sudo udevadm trigger --subsystem-match=usb --attr-match=idVendor=$vendor || true
  done
}

if [ "$uninstall" = 1 ]; then
  echo "Removing MagicCraft from $prefix…"
  for f in "${installed[@]}" "${renamed[@]}"; do rm -f "$prefix/$f"; done
  refresh
  if [ "$udev" = 1 ] && [ -e "$rule" ]; then
    echo "Removing the udev rule (needs sudo)…"
    sudo rm -f "$rule"
    reload_udev
  fi
  echo "Done. Your settings and projects stay in ~/.config/magiccraft and ~/.local/share/magiccraft,"
  echo "and downloaded card images in ~/.cache/magiccraft (safe to delete)."
  exit 0
fi

if [ -x "$here/magiccraft" ]; then
  # A release download: the program is already built.
  program="$here/magiccraft"
else
  root="$(dirname "$here")"
  echo "Building (release)…"
  cargo build --release --locked --manifest-path "$root/Cargo.toml"
  program="$root/target/release/magiccraft"
fi

echo "Installing into $prefix…"
install -Dm755 "$program" "$prefix/bin/magiccraft"
install -Dm644 "$here/magiccraft.desktop" "$prefix/share/applications/magiccraft.desktop"
install -Dm644 "$here/icons/magiccraft.svg" "$prefix/share/icons/hicolor/scalable/apps/magiccraft.svg"
install -Dm644 "$here/icons/magiccraft-256.png" "$prefix/share/icons/hicolor/256x256/apps/magiccraft.png"
install -Dm644 "$here/magiccraft.xml" "$prefix/share/mime/packages/magiccraft.xml"
for f in "${renamed[@]}"; do rm -f "$prefix/$f"; done
refresh

if [ "$udev" = 1 ]; then
  echo "Installing the udev rule for Silhouette cutters (needs sudo)…"
  sudo install -Dm644 "$here/70-silhouette-cameo.rules" "$rule"
  reload_udev
  echo "Unplug the cutter and plug it back in."
fi

case ":$PATH:" in
  *":$prefix/bin:"*) ;;
  *) echo "Note: $prefix/bin isn't on your PATH." ;;
esac
echo "Done. Start it from your app menu or run: magiccraft"
