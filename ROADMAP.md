# Roadmap

What's planned on the way to 1.0. MagicCraft is for Linux. A release is done when its
list is: the dates follow the work. What's already out is in [CHANGELOG.md](CHANGELOG.md).

## 0.3.0: design and cut anything, tried on real hardware

After the first runs on a Silhouette Cameo 5 and an Epson ET-2980:

- Fixes from those runs: the test cut, reading the registration marks, calibration,
  margins, lining up the backs and measuring the colour.
- Default blade settings for card stock, from real cuts.
- Troubleshooting written from what actually goes wrong.

And designs of your own, not only cards: paper crafts, vinyl, iron-on and stickers.
Ticked off as each one is done:

### Designing

- [x] A design canvas the size of the mat: rulers, snapping, align and distribute,
      group, layers
- [ ] Shapes, and a starter library of them
- [x] Text in any installed font, with letter and line spacing, and curved text
- [x] SVG and DXF import
- [ ] Pictures (PNG and JPG), with background removal and image trace
- [x] Weld, slice, unite, subtract, intersect and exclude
- [x] Offset
- [x] Contour: leave out parts of a shape's outline
- [ ] Attach: keep shapes where they are on the mat
- [x] Flatten: print a shape's fill and cut only its outline
- [x] Warp
- [ ] Pattern fills for printed designs
- [ ] Templates: boxes, envelopes, gift tags, folded cards and cake toppers

### Tools and line types

- [ ] Draw with pens, with single-line fonts
- [ ] Score fold lines
- [ ] Perforated and dashed cuts
- [ ] Both tool holders in one job, in the right order
- [ ] The Kraft and rotary blades, the punch tool (rhinestone templates) and the Heat Pen
- [x] Inner cuts before outer ones
- [x] Textured foil: a stylus presses grooves into foil laid over the print, following
      the art, a pattern, or both

### Materials and cutting

- [ ] A material library, and your own materials, each with its cut settings (each
      paper too, so choosing textured card stock chooses its blade force and depth)
- [ ] Mirroring for iron-on and sublimation
- [ ] Kiss-cut sticker sheets
- [x] Print then cut any design
- [ ] A mat preview, with designs split across mats by colour and pieces moved between
      mats
- [x] Nesting
- [x] Tiling designs bigger than the mat
- [ ] Cutting from the roll, without a mat
- [x] Weeding lines and boxes

## 0.4.0: publishing

- Signed releases, checked by the in-app updater, so a download is known to come from
  this project and not only to have arrived whole.
- On Flathub, built from source.
- `magiccraft` and `magiccraft-bin` on the AUR, updated with each release.
- An easier way to install the cutter's udev rule alongside the Flatpak.

## 0.5.0: ready for 1.0

- The project file format settled.
- Large decks and cubes stay quick.
- Keyboard use and accessibility throughout.
- Other Silhouette cutters (Portrait, Cameo 4) where they work the same way.

## 1.0.0

- The whole run (print the fronts and backs, cut, check the colour) done many times on
  real hardware.
- Projects saved by 1.0 open in every later version.
- Every way of installing it gets signed updates from inside the app.
- No known bug that loses work.
