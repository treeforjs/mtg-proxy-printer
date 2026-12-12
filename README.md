# MTG Proxy Printer

A Linux desktop app for making card proxies with **print and cut**: lay the cards
out on a sheet, print it on your inkjet (written with Epson printers in mind),
then let a **Silhouette Cameo 5** read the registration marks and cut every card
out with rounded corners. No Silhouette Studio, no Windows.

![Cards view, light appearance](docs/images/cards-light.png)

| Print | Cut |
| --- | --- |
| ![Print view, dark appearance](docs/images/print-dark.png) | ![Cut view, dark appearance](docs/images/cut-dark.png) |

## What it does

- **Add cards** by pasting a deck list. The images come from
  [Scryfall](https://scryfall.com) and are cached on disk. You can also add your own
  images (PNG, JPEG, WebP, BMP, GIF, TIFF). Images that already have a 1/8 in bleed
  (the usual "MPC" size) are detected and trimmed correctly.
- **Lay out sheets** on Letter, A4 or Legal paper, portrait or landscape, with
  standard (63 × 88 mm), poker or Japanese small cards. The app adds bleed, mirrors
  the card edges into it and fills transparent corners so cuts never show white.
- **Registration marks**: Silhouette's type 1 marks (a square and two corner
  brackets) are drawn clear of the cards, and their size adapts to the sheet.
- **Print** through CUPS at exactly 100% (`print-scaling=none`), with a choice of
  quality and paper type. You can also save the sheets as a PDF.
- **Cut** each printed sheet on the Cameo over USB. The cutter finds the marks, cuts
  each card's rounded rectangle with a little overcut, and parks the blade.
- **Calibrate** once with a printable target sheet, so cuts land exactly on the card
  edges for your printer.
- Several projects open in tabs, undo for every edit, a command palette (Ctrl+K),
  and light and dark appearances. A command line covers the same jobs for scripts.

The interface follows the [craft-ui](https://github.com/treeforjs/craftworks)
design system.

## Hardware

**Cutters.** The Silhouette Cameo 5 is the target. The Cameo 5 Plus, Cameo 4 /
4 Plus / 4 Pro, Cameo Pro MK II and Portrait 3 / 4 use the same protocol and are
recognised too.

> **Status.** The cutter protocol is tested against a simulated cutter. It hasn't
> been run on a real machine yet. Use **Dry run** (Cut view) to try the whole flow
> without a cutter. Do your first real cut on a spare sheet, and please report how
> it goes.

**Printers.** Any printer that CUPS can drive. Epson EcoTank and Expression models
work well on matte card stock. Registration marks must print solid black: avoid
glossy or laminated paper, which can confuse the cutter's optical sensor.

## Install

### 1. Build requirements

- Rust 1.90 or newer ([rustup.rs](https://rustup.rs))
- A C compiler (for the TLS library):
  `sudo apt install build-essential` on Debian and Ubuntu, `sudo dnf install gcc` on Fedora

### 2. Runtime requirements

- CUPS command-line tools: `cups-client` on Debian and Ubuntu, `cups-client` or
  `cups` on Fedora and Arch
- `xdg-desktop-portal` (file dialogs), already present on GNOME and KDE desktops
- OpenGL graphics (Mesa), on X11 or Wayland

### 3. Build and install

```sh
git clone https://github.com/treeforjs/mtg-proxy-printer
cd mtg-proxy-printer
packaging/install.sh
```

`install.sh` builds a release binary and installs it into `~/.local` (set `PREFIX`
to change that), together with a desktop entry, an icon and the `.mtgproxy` file
type. It also installs a udev rule (it asks for `sudo`) so you can use the cutter
without root. Pass `--no-udev` to skip the rule.

To install the rule by hand:

```sh
sudo cp packaging/70-silhouette-cameo.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

Then unplug the cutter and plug it back in.

## How to use it

### 1. Cards

Choose **Add cards** and paste a deck list. Most export formats work:

```text
4 Lightning Bolt
4x Counterspell
1 Sol Ring (C21) 263
1 Brazen Borrower // Petty Theft (ELD) 39 *F*
SB: 2 Pyroblast
```

A set code and collector number pick that exact printing. Without them you get the
default printing. Section headers (Deck, Sideboard, Commander…), comments and blank
lines are skipped. Double-faced cards get both faces.

Or choose **Add images**, or drop image files onto the window. Select a card on the
sheet to change its copies, replace its image or remove it.

### 2. Print

- Pick the paper size and printer. Leave the registration marks at their defaults
  unless the cutter has trouble finding them.
- Load card stock and choose **Print sheets** (Ctrl+P).
- Sheets always print at 100%: never "fit to page", because scaling moves every cut.
- Let the ink dry for a few minutes before cutting.

### 3. Cut

- Switch the Cameo on and connect it by USB. Its status shows in the Cut view and
  the status bar.
- Put the printed sheet on the cutting mat the way the preview shows it, with the
  black square at the top left, square against the mat's grid corner.
- Choose **Cut sheet 1**. When asked, load the mat with the button on the Cameo.
- The cutter reads the marks, cuts the cards and parks the blade. Unload the mat,
  load the next sheet, and repeat.

**Blade starting points (AutoBlade).** Depth 7, force 30, speed 10 and 2 passes is
a careful start for 65–80 lb (175–215 gsm) card stock. For heavier stock raise the
depth to 8–10 and the force towards 33 (the maximum), and slow down. Always test on
a spare sheet first.

### 4. Calibrate (once per printer)

Printers rarely put ink exactly where the PDF says, so cuts can land a fraction of a
millimetre off. To correct that:

1. In the Cut view, open **Calibration** and choose **Print** (or save the PDF and
   print it at 100%).
2. Put the page on the mat as described above and choose **Cut**. The cutter
   cuts a short slit across each of the five rulers.
3. At each target, read where the vertical slit crosses the **X** ruler and where
   the horizontal slit crosses the **Y** ruler, in millimetres. Right and down are
   positive.
4. Enter the average readings and choose **Apply readings**. The offsets update,
   and you can undo the change from the notification.

Cut the calibration sheet again to check: both readings should be close to 0.

## Command line

The app's jobs can also run from a terminal. They share the app's blade, printer and
calibration settings.

```text
mtg-proxy-printer [PROJECT.mtgproxy]       Open the app
mtg-proxy-printer devices                  List cutters and printers
mtg-proxy-printer import DECK.txt OUT.mtgproxy
                                           Look up a deck list on Scryfall and save a project
mtg-proxy-printer pdf PROJECT OUT.pdf      Write the print sheets
mtg-proxy-printer print PROJECT            Print the sheets at 100%
mtg-proxy-printer cut PROJECT --sheet N [--dry-run] [--svg OUT.svg]
                                           Cut one printed sheet (sheets count from 1)
mtg-proxy-printer calibration-pdf OUT.pdf [--paper letter|a4|legal]
mtg-proxy-printer cut-calibration [--paper letter|a4|legal] [--dry-run]
```

`--svg` writes the cut paths over the marks, so you can check a job by eye before
cutting.

## Files

| What | Where |
| --- | --- |
| Projects | `*.mtgproxy` (JSON). Images beside the project are stored as relative paths |
| Settings | `~/.config/mtg-proxy-printer/settings.json` |
| Scryfall images and prepared print images | `~/.cache/mtg-proxy-printer/` (safe to delete) |

## Troubleshooting

**"No cutter found."** Check that the Cameo is switched on and connected by USB
(not only Bluetooth). Then run `mtg-proxy-printer devices`.

**"No permission to use the cutter."** Install the udev rule (see Install), then
unplug the cutter and plug it back in.

**"The cutter is busy."** Another program has the cutter open, for example Silhouette
Studio in a virtual machine, or a CUPS queue that was created automatically for it.
Close that program, or delete the queue in your printer settings.

**The cutter can't find the registration marks.**

- Make sure the sheet sits square in the top-left corner of the mat.
- Check that the marks printed dark black and nothing covers them (tape, a glossy
  coating, strong light from a window).
- Try a thicker mark line or a larger inset under **Print › Registration marks**.

**Cuts are consistently off in one direction.** Run the calibration (above). If the
error grows across the sheet, the printer is scaling: check the print dialog and the
driver's settings for any "fit" or "borderless expansion" option.

**Cuts wander or the card stock slips.** Use a mat that's still sticky, turn on
**Track enhancing** under Cut › Advanced, and slow the speed down.

## Building and testing

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

The app is written to never crash: `unwrap`, `expect`, `panic!` and unchecked
indexing are denied outside tests. Every failure becomes a message to the person
using the app.

## Credits

- The Silhouette cutter protocol is documented from
  [inkscape-silhouette](https://github.com/fablabnbg/inkscape-silhouette),
  [py_silhouette](https://github.com/mossblaser/py_silhouette) and
  [silhouette-card-maker](https://github.com/Alan-Cha/silhouette-card-maker).
  No code was copied from them.
- Card data and images: [Scryfall](https://scryfall.com).
- Design system: [craft-ui](https://github.com/treeforjs/craftworks).
- Fonts: [Inter](https://rsms.me/inter/) and
  [JetBrains Mono](https://www.jetbrains.com/lp/mono/), SIL Open Font License.
- Icons: [Lucide](https://lucide.dev), ISC License.

## Disclaimer

Proxies are for casual and playtest games, not for sale or for sanctioned play. This
project isn't affiliated with or endorsed by Wizards of the Coast, Silhouette
America, Epson or Scryfall. Magic: The Gathering is a trademark of Wizards of the
Coast LLC. Please follow
[Scryfall's API guidelines](https://scryfall.com/docs/api); the app limits its
request rate and caches images to keep the load light.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT License](LICENSE-MIT), at your option. The bundled fonts and icons keep their
own licenses (see `assets/`).
