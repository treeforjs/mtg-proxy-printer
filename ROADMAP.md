# Roadmap

What's planned on the way to 1.0. MagicCraft is for Linux. A release is done when its
list is: the dates follow the work. What's already out is in [CHANGELOG.md](CHANGELOG.md).

## 0.3.0: design and cut anything

Designs of your own, not only cards: paper crafts, vinyl, iron-on and stickers.
Ticked off as each one is done:

### Designing

- [x] A design canvas the size of the mat: rulers, snapping, align and distribute,
      group, layers
- [x] Shapes, and a starter library of them
- [x] Text in any installed font, with letter and line spacing, and curved text
- [x] SVG and DXF import
- [x] Pictures (PNG and JPG), with background removal and image trace
- [x] Weld, slice, unite, subtract, intersect and exclude
- [x] Offset
- [x] Contour: leave out parts of a shape's outline
- [x] Attach: keep shapes where they are on the mat
- [x] Flatten: print a shape's fill and cut only its outline
- [x] Warp
- [x] Pattern fills for printed designs
- [x] Templates: boxes, envelopes, gift tags, folded cards and cake toppers
- [x] Point editing: move, add and delete a shape's points and curves, and split and
      join outlines
- [x] Pen and freehand tools, to draw lines and curves straight on the canvas
- [x] Repeats: copies of a shape in a grid or round a circle
- [x] Export a design as SVG, DXF, PDF or PNG
- [x] A deck box sized for the deck in a project and the sleeves it's in
- [x] Card dividers with tabs, by set or colour, printed and cut
- [x] Counters and tokens to punch out: +1/+1, poison, life and the like
- [x] A picture into layers of vinyl: its colours flattened, and each traced into a
      layer of its own
- [x] Text along any path, not only round a circle
- [x] Guides dragged out of the rulers, for shapes to snap to
- [x] Designs from a list: a copy for each name or line, for name tags, place cards and
      labels
- [x] A deck box printed with the deck's name and a card's art
- [x] Jigsaw puzzles from a picture
- [x] QR codes and barcodes
- [x] Monograms
- [x] Scan to cut: a drawing scanned on the printer's scanner, traced into a design
- [x] PDF, EPS and Illustrator import
- [x] Paper dice: d4 to d20 nets with glue tabs and printed numbers
- [x] Cones and cylinders unrolled: lampshades, party hats and cup sleeves
- [x] Pop-up cards: V-folds, parallel folds and a pop-up from a picture
- [x] Shadow boxes: a picture in stacked layers of card, with spacer frames
- [x] Papercraft from 3D models: an OBJ or STL unfolded into nets with numbered tabs
- [x] Sewing and quilting: pattern pieces with seam allowance and notches
- [x] A photo drawn with the pen: hatching, stippling or one continuous line
- [x] A spin-down life counter: a printed dial on two discs joined with a brad
- [ ] Gift boxes: pillow, gable and hinged-lid boxes
- [ ] Mirror symmetry: draw once and it repeats round a centre, for mandalas and
      snowflakes

### Tools and line types

- [x] Draw with pens, with single-line fonts
- [x] Score fold lines
- [x] Perforated and dashed cuts
- [x] Fills for pens: a shape's inside shaded with pen lines, for pens and the Heat Pen
- [x] Stencil bridges, so the middles of letters like O and A stay on
- [x] Both tool holders in one job, in the right order
- [x] The Kraft and rotary blades, the punch tool (rhinestone templates) and the Heat Pen
- [x] Inner cuts before outer ones
- [x] Textured foil: a stylus presses grooves into foil laid over the print, following
      the art, a pattern, or both
- [x] A choice of foils (laminates, printable foil stock, mirror and holographic card),
      each with its own stylus settings

### Materials and cutting

- [x] A material library, and your own materials, each with its cut settings (each
      paper too, so choosing textured card stock chooses its blade force and depth)
- [x] Mirroring for iron-on and sublimation
- [x] Kiss-cut sticker sheets
- [x] Print then cut any design
- [x] Bleed for printed designs, so a cut a little off leaves no white edge
- [x] Printed designs over several pages, printed and cut in one go
- [x] A mat preview, with designs split across mats by colour and pieces moved between
      mats
- [x] Nesting
- [x] Tiling designs bigger than the mat
- [x] Cutting from the roll, without a mat
- [x] Weeding lines and boxes
- [x] Registration marks for layered vinyl, so each colour lines up on the one below
- [x] Material stock: what's left of each roll or pack, taken off after each cut
- [x] Cut history: past jobs and their settings, to cut one again or note how it went

### Cards

- [ ] A whole set or cube downloaded ahead of time, to add and print its cards with
      no internet

## 0.4.0: tried on real hardware

After the first runs on a Silhouette Cameo 5 and an Epson ET-2980, going through
[the hardware checklist](docs/hardware-checklist.md):

- Fixes from those runs: the test cut, reading the registration marks, calibration,
  margins, lining up the backs and measuring the colour.
- Default blade settings for card stock, from real cuts.
- Stylus settings for each foil, and the cut for laminated sheets, from real presses.
- Troubleshooting written from what actually goes wrong.

## 0.5.0: publishing

- [x] Signed releases, checked by the in-app updater, so a download is known to come from
      this project and not only to have arrived whole.
- [ ] On Flathub, built from source.
- [ ] `magiccraft` and `magiccraft-bin` on the AUR, updated with each release.
- [ ] An easier way to install the cutter's udev rule alongside the Flatpak.

## 0.6.0: ready for 1.0

- [x] The project file format settled.
- [x] Large decks and cubes stay quick.
- [x] Keyboard use and accessibility throughout.
- [ ] Other Silhouette cutters (Portrait, Cameo 4) where they work the same way.

## 1.0.0

- The whole run (print the fronts and backs, cut, check the colour) done many times on
  real hardware.
- Projects saved by 1.0 open in every later version.
- Every way of installing it gets signed updates from inside the app.
- No known bug that loses work.
