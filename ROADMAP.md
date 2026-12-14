# Roadmap

What's planned on the way to 1.0. A release is done when its list is: the dates follow
the work. What's already out is in [CHANGELOG.md](CHANGELOG.md).

## 0.3.0: on real hardware

After the first runs on a Silhouette Cameo 5 and an Epson ET-2980:

- Fixes from those runs: the test cut, reading the registration marks, calibration,
  margins, lining up the backs and measuring the colour.
- Default blade settings for card stock, from real cuts.
- Cut settings for each paper, so choosing a paper (textured card stock, say) chooses
  its blade force and depth too.
- Troubleshooting written from what actually goes wrong.

## 0.4.0: publishing

- Signed releases, checked by the in-app updater, so a download is known to come from
  this project and not only to have arrived whole.
- On Flathub, built from source.
- `magiccraft` and `magiccraft-bin` on the AUR, updated with each release.
- An easier way to install the cutter's udev rule alongside the Flatpak.

## 0.5.0: print and cut anything

- Stickers and labels from any image: lay images out on a sheet, outline each one at a
  set distance, print, and cut along the outline.

## 0.6.0: designs that are only cut

For vinyl, iron-on and paper crafts:

- SVG import, text and basic shapes.
- Weld and slice overlapping shapes.
- Mirroring for iron-on.
- Mats and material presets.

## 0.7.0: macOS

- Printing through the Mac's own CUPS, the cutter over USB, and scanning where the
  scanner has a driver for it.
- A signed download, updated from inside the app.

## 0.8.0: Windows

- Printing through Windows' printing, the cutter over USB, and scanning through WIA.
- An installer, updated from inside the app.

## 0.9.0: ready for 1.0

- The project file format settled.
- Large decks and cubes stay quick.
- Keyboard use and accessibility throughout.
- Other Silhouette cutters (Portrait, Cameo 4) where they work the same way.

## 1.0.0

- The whole run (print the fronts and backs, cut, check the colour) done many times on
  real hardware.
- Projects saved by 1.0 open in every later version.
- Every way of installing it, on Linux, macOS and Windows, gets signed updates from
  inside the app.
- No known bug that loses work.
