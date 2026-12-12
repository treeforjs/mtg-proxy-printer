# Changelog

Each release's downloads (a `.deb` and a tarball that installs without building) are on
the [releases page](https://github.com/treeforjs/mtg-proxy-printer/releases).

## 0.1.0 (not released yet)

The first release.

### Cards

- Add cards from a pasted deck list, a deck link (Moxfield, Archidekt, MTGGoldfish,
  Deckstats, TappedOut, AetherHub, Scryfall), a Cube Cobra cube or profile, or a CSV
  card list. Search Scryfall from the Cards panel.
- Leave out basic lands on import, and add the tokens and emblems the cards make.
- Choose each card's printing from every one Scryfall has.
- Add your own images (PNG, JPEG, WebP, BMP, GIF, TIFF). Images with a 1/8 in bleed
  are trimmed correctly.
- Export the list for a deck site, or as CSV.

### Print

- Sheets on Letter, A4 or Legal, portrait or landscape, with standard, poker or
  Japanese small cards, mirrored bleed and Silhouette type 1 registration marks.
- Print through CUPS at exactly 100%, or save the sheets as a PDF.
- Card backs on the other side of each sheet: the standard back or your own image.
- Reprint badly printed or cut cards on a sheet of their own.
- Papers: each paper or card stock keeps its own paper type and colour settings.
- Brightness, contrast and saturation settings, and a colour test sheet.

### Colour measured with a scanner

- Print a colour chart with proxies of cards you own, scan it beside the real cards,
  and the app corrects each colour channel for that paper.
- Scans are made through SANE at the scanner's highest bit depth (16 bits per colour
  where the driver offers it), at 300 dpi, the same way every time.
- The scanner's lamp is calibrated from a blank sheet, and its light is evened out
  across the glass by any amount.

### Cut

- Cut each printed sheet on a Silhouette Cameo 5 (and the Cameo 4, Cameo Pro and
  Portrait 3 / 4) over USB, with no Silhouette Studio.
- A test cut on blank paper, and a dry run that needs no cutter.
- Five-target calibration of the printer's shift and stretch.

### Everything else

- Projects in tabs, undo for every edit, a command palette (Ctrl+K), light and dark
  appearances.
- A command line for every job.
- Installs as a `.deb`, from a tarball, or built from source with `packaging/install.sh`.
  The installer can uninstall it again.
