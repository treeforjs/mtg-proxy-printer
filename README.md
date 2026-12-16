# MagicCraft

[![CI](https://github.com/treeforjs/mtg-proxy-printer/actions/workflows/ci.yml/badge.svg)](https://github.com/treeforjs/mtg-proxy-printer/actions/workflows/ci.yml)

A Linux desktop app for making card proxies with **print and cut**: lay the cards
out on a sheet, print it on your inkjet (written with Epson printers in mind),
then let a **Silhouette Cameo 5** read the registration marks and cut every card
out with rounded corners. No Silhouette Studio, no Windows.

![Cards view, light appearance](docs/images/cards-light.jpg)

| Print | Cut |
| --- | --- |
| ![Print view, dark appearance](docs/images/print-dark.jpg) | ![Cut view, dark appearance](docs/images/cut-dark.jpg) |

## What it does

- **Add cards** by pasting a deck list, a link to a deck (Moxfield, Archidekt,
  MTGGoldfish, Deckstats, TappedOut, AetherHub, Scryfall), a Cube Cobra cube or a
  Cube Cobra profile (pick one of its cubes), or by opening a CSV card list. Or
  **search Scryfall** from the Cards panel and click the printings you want, or add
  everything a search finds. Basic lands can be left out, and the tokens and emblems
  your cards make are one click away.
- **Choose printings.** When a list names only the card, Scryfall picks a printing.
  The app marks those cards and lets you go through them, picking the printing you
  want from every one Scryfall has. Images come from [Scryfall](https://scryfall.com) and are
  cached on disk. You can also add your own images (PNG, JPEG, WebP, BMP, GIF, TIFF).
  Images that already have a 1/8 in bleed (the usual "MPC" size) are detected and
  trimmed correctly.
- **Export the list** for Moxfield, Archidekt, AetherHub, MTGGoldfish, TappedOut,
  Deckstats or Cube Cobra, or as a CSV file, so a list put together here can go
  back to a deck site.
- **Make playtest cards**: a name, mana cost, type and rules text, and your own art
  if you like, drawn in a plain frame, for spoilers and custom cube cards.
- **Low-ink copies** of a deck: each card as its text, black on white, from Scryfall,
  for about a twentieth of the ink, to playtest a deck before printing it in colour.
- **Lay out sheets** on Letter, A4 or Legal paper, portrait or landscape, with
  standard (63 × 88 mm), poker or Japanese small cards. The app adds bleed, mirrors
  the card edges into it and fills transparent corners so cuts never show white.
- **Registration marks**: Silhouette's type 1 marks (a square and two corner
  brackets) are drawn clear of the cards, and their size adapts to the sheet.
- **Print** through CUPS at exactly 100% (`print-scaling=none`), with a choice of
  quality and paper type. You can also save the sheets as a PDF.
- **Papers**: each paper or card stock you use keeps its own paper type and colour
  settings, so switching stock is one choice in the Print panel.
- **Stock**: keep count of each material and paper, as sheets or a roll. Each cut or
  print takes off what it used, Home lists what's running low, and a job that needs
  more than is left says so before it starts.
- **Cut history**: every cut and print, with its material, settings and how long it
  took, a note on how it went, its settings to use again, and an export to CSV.
- **Measure colour with a scanner.** Print a colour chart, with proxies of cards you
  own, and scan it next to the real cards. The app measures how the printer prints on
  that paper and corrects each colour channel to match. Every reading is taken
  against the bare paper under the scanner's own lamp, so neither the lamp's light
  nor the paper's tint ends up in the correction.
- **Card backs** go on the other side of each sheet: the standard Magic back, or an
  image of your own. Brightness, contrast and saturation settings and a colour test
  sheet adjust colour by eye too.
- **Reprint** a card that printed or cut badly: it goes on a Reprints sheet of its
  own, to print and cut with the next batch.
- **Fill the last sheet.** When the last sheet has empty spots, fill them with the
  tokens your cards make, the cards waiting in Reprints, or spare copies of a card,
  rather than waste the card stock.
- **Cut** each printed sheet on the Cameo, over USB or Bluetooth. The cutter finds the marks, cuts
  each card's rounded rectangle with a little overcut, and parks the blade.
- **Textured foil.** Lay foil over a printed sheet and a stylus in the Cameo's
  second tool holder presses grooves into it, lined up with the print by the marks:
  grooves that follow the shapes in the art, a pattern (hammered, lines, crosshatch,
  waves, rings, rays or a swirl), or both, over the whole card, its gold, its art or
  its frame. Then the sheet is cut without moving the mat.
- **Keep track of a long run.** Each sheet is ticked as its front and back go to the
  printer and as it comes off the cutter, and the ticks are saved with the project.
  After a jam or a break, print just the sheets still to do, such as sheets 9 to 15.
- **Calibrate** once with a printable target sheet. Five targets measure the
  printer's shift and any stretch from the paper feed, so cuts land on the card edges
  across the whole sheet.
- **Set up the cutter and printer** a step at a time: the hardware checklist in the
  app, with figures of what to do, buttons that do each step, what the app sees of the
  cutter and printer, and boxes for what to write down, kept as you go and exported
  filled in.
- **Design your own** shapes to cut, not only cards: for paper crafts, vinyl, iron-on
  and stickers. Squares, circles, stars, hearts, polygons and lines on a canvas the
  size of the mat, with rulers, snapping, align and distribute, groups and layers.
- Several projects open in tabs, undo for every edit, a command palette (Ctrl+K),
  light and dark appearances, and unsaved work kept safe from a crash. A command line covers the same jobs for scripts.

The interface follows the [craft-ui](https://github.com/treeforjs/craftworks)
design system. What's planned next, on the way to 1.0, is in [ROADMAP.md](ROADMAP.md).

## Hardware

**Cutters.** The Silhouette Cameo 5 is the target. The Cameo 5 Plus, Cameo 5 Alpha /
Alpha Plus, Cameo 4 / 4 Plus / 4 Pro, Cameo Pro MK II and Portrait 3 / 4 use the same
protocol and are recognised too.

**Connecting the cutter.** Use its USB cable, or Bluetooth. For Bluetooth, pair the
cutter in your system's Bluetooth settings first: MagicCraft finds a paired cutter by
itself, but doesn't pair one. Switch the cutter on before a cut: it's connected when
the cut starts, and given back to your system when it ends. The Cut step's Cutter
section, the status bar and `magiccraft devices` show *Bluetooth* beside its name.
Bluetooth is slower than USB, so with a cutter on both, MagicCraft cuts over USB and
says so. With more than one cutter, choose the one to cut with under Cut › Cutter,
**Cut with**: it's remembered.

> **Status.** The cutter protocol is tested against a simulated cutter. It hasn't
> been run on a real machine yet. Use **Dry run** (Cut view) to try the whole flow
> without a cutter (a dry run ticks nothing off: not *Try a test cut* on Home, nor a
> sheet, mat, page or tile), and a **Test cut** (below) for the first real cut: it
> needs no printer. Please report how it goes.
> [The hardware checklist](docs/hardware-checklist.md) goes through the first runs on a
> Cameo 5 Alpha and an Epson ET-2980 step by step, and *Set up the cutter and printer*
> in the app goes through it with you.

**Printers.** Any printer that CUPS can drive. Epson EcoTank and Expression models
work well on matte card stock. Registration marks must print solid black: avoid
glossy or laminated paper, which can confuse the cutter's optical sensor.

## Install

### 1. Runtime requirements

- CUPS command-line tools: `cups-client` on Debian, Ubuntu and Fedora, `cups` on
  Arch
- `xdg-desktop-portal` (file dialogs), already present on GNOME and KDE desktops
- OpenGL graphics (Mesa), on X11 or Wayland
- Optional, to scan from the app: SANE's `scanimage` (`sane-utils` on Debian and
  Ubuntu, `sane-backends` on Fedora, `sane` on Arch) and a driver for your scanner.
  SANE's own Epson driver doesn't list the ET-2980, so for it install Epson's Linux
  driver, Epson Scan 2 (`epsonscan2`, with its network plugin to scan over Wi-Fi).
  Many other network scanners work with `sane-airscan`. `scanimage -L` should list
  the scanner. Without SANE you can still open scans made another way.
- Optional, to import EPS files and PDF text that isn't outlined: Ghostscript
  (`ghostscript` on Debian, Ubuntu, Fedora and Arch).

### 2. Download a release

Each release on the [releases page](https://github.com/treeforjs/mtg-proxy-printer/releases)
has these downloads for 64-bit PCs:

- **Debian, Ubuntu, Linux Mint, Pop!_OS** and other distributions that use `.deb`
  packages: `magiccraft_<version>-1_amd64.deb`.

  ```sh
  sudo apt install ./magiccraft_*_amd64.deb
  ```

  It brings in what the app needs and installs the udev rule that lets you use the
  cutter on USB without root. If the cutter is plugged in, unplug it and plug it back
  in afterwards. To remove
  it: `sudo apt remove magiccraft`.

- **Any other distribution**: `magiccraft-<version>-x86_64-linux.tar.gz`.

  ```sh
  tar -xzf magiccraft-*-x86_64-linux.tar.gz
  magiccraft-*-x86_64-linux/install.sh
  ```

  `install.sh` installs into `~/.local` (set `PREFIX` to change that), with a desktop
  entry, an icon and the `.mtgproxy` file type, and installs the udev rule (it asks
  for `sudo`; pass `--no-udev` to skip it). `install.sh --uninstall` removes it all
  again. Your settings and projects are kept.

- **Flatpak**, on any distribution: `magiccraft-<version>-x86_64.flatpak` (from 0.2.0
  on).

  ```sh
  flatpak install --user magiccraft-*-x86_64.flatpak
  flatpak run io.github.treeforjs.MagicCraft
  ```

  It runs on the Freedesktop runtime from Flathub, and prints, scans and reads
  PostScript with the system's CUPS, SANE and Ghostscript, which it runs outside its
  sandbox (install `cups`, `sane` and `ghostscript` as for the others). A Flatpak can't install the udev rule, so install that by hand
  (see below) to use the cutter on USB. Over Bluetooth it needs nothing more. Its settings and images are kept under
  `~/.var/app/io.github.treeforjs.MagicCraft/`.

- **Arch Linux**: `magiccraft-bin-<version>-1-x86_64.pkg.tar.zst` (from 0.2.0 on), the
  prebuilt program as a pacman package, udev rule included.

  ```sh
  sudo pacman -U magiccraft-bin-*-x86_64.pkg.tar.zst
  ```

`SHA256SUMS` lists each download's checksum: `sha256sum -c SHA256SUMS --ignore-missing`.

**Checking a download.** From 0.3.0 on, each download has a signature beside it, the
same name with `.minisig` on the end, made with the project's release key. A checksum
only shows that a file arrived whole; the signature shows it comes from this project.
To check one, install `minisign` (`sudo apt install minisign`, `sudo dnf install
minisign` or `sudo pacman -S minisign`), download the file and its `.minisig` into the
same folder, and run, there:

```sh
minisign -Vm magiccraft-0.3.0-x86_64-linux.tar.gz -P RWQLfFsxgK0s92uKPs/C3yG3nBMHD/paUERQ4fhMirVVe+VlpeaiSBcL
```

It says `Signature and comment signature verified`, then the trusted comment, which
names the version and the file: `MagicCraft 0.3.0 magiccraft-0.3.0-x86_64-linux.tar.gz`.
Anything else, or a comment naming another version or file, means it isn't the file
that was released: don't install it. The key, ID `F72CAD80315B7C0B`, is also in
`packaging/magiccraft-release.pub` (use `-p packaging/magiccraft-release.pub` in place
of `-P` and the key). `SHA256SUMS` is signed too, so checking `SHA256SUMS.minisig` and
then running `sha256sum -c` checks every download at once.

### 3. Or build it from source

You need Rust 1.95 or newer ([rustup.rs](https://rustup.rs)) and a C compiler for the
TLS library: `sudo apt install build-essential` on Debian and Ubuntu,
`sudo dnf install gcc` on Fedora.

```sh
git clone https://github.com/treeforjs/mtg-proxy-printer magiccraft
cd magiccraft
packaging/install.sh
```

`install.sh` builds a release binary and installs it as above, with the same
`--no-udev` and `--uninstall` options.

To install the udev rule by hand (it's for USB: Bluetooth needs none):

```sh
sudo cp packaging/70-silhouette-cameo.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

Then, if the cutter is plugged in, unplug it and plug it back in.

**Arch Linux.** `packaging/arch/PKGBUILD` builds the latest release into a package, so
pacman installs, updates and removes it like any other, udev rule included (if the
cutter is plugged in, unplug it and plug it back in afterwards):

```sh
sudo pacman -S --needed base-devel rust
git clone https://github.com/treeforjs/mtg-proxy-printer magiccraft
cd magiccraft/packaging/arch
makepkg -si
```

Or build the package in `packaging/arch-bin` instead: it installs the prebuilt program
from the release tarball, so nothing is compiled and `rust` isn't needed. Install
`cups` to print and `sane` to scan, if you haven't already.

**New versions.** Each time the app starts, it looks at the releases page and says
when a newer version is out. *Check for updates* (in the command palette, or Settings under New
versions) looks now. It shows what's new, and nothing is downloaded until you click
**Download and install**. Then it downloads the new version, checks its signature with
the release key built into the app and its checksum against the release's `SHA256SUMS`,
and installs it the same way you installed this one:

| Installed with | The update |
| --- | --- |
| `install.sh` from a release | installs over this copy, where it is |
| The Flatpak | is installed with flatpak |
| The `.deb` | is installed with apt, which asks for your password |
| pacman (`magiccraft-bin` or `packaging/arch`) | is installed with pacman as `magiccraft-bin`, which asks for your password |
| Built from source | shows the steps instead: `git pull`, then `packaging/install.sh` |

**Restart now** opens the new version with the projects you had open (save them
first). Without `pkexec` to ask for the password, the package is left in your
Downloads folder with the command that installs it. On the command line,
`magiccraft upgrade` does the same, asking before it downloads (`--yes` doesn't ask;
`--check` only looks). Turn off the look at start in Settings, under New versions.

An update without its signature, one that doesn't match it, or one signed as another
version or file (an older release's, say) isn't saved or installed: the app says which,
and leaves this copy as it is. MagicCraft 0.2.0 and older don't check signatures: they
update to the first signed version (0.3.0, or whichever is out by then) by its checksum
only, so check that download by hand (see **Checking a download** above) to be sure of
it. Every update after that is checked.

## How to use it

**Getting set up.** Until the one-time setup is done, Home shows a checklist: the
printer found, the cutter connected, a test cut, the cutter calibrated, the backs
lined up and the colour checked. Each step ticks itself off once it's done (a
calibration or nudge set before counts too), and most have a button for the next
thing to do. **Hide** puts it away; *Show the setup checklist* in the command palette
brings it back.

**Set up the cutter and printer** goes through the
[hardware checklist](docs/hardware-checklist.md) with you a step at a time: from
**Getting set up** on Home, the Help window, or the command palette. Choose a step from
the list down the side, or go through them with **Next**. Each step says what to do,
with figures of it (which tool goes in which holder, how the mat goes in, pairing the
cutter in KDE's Bluetooth settings, where the paper goes in the printer, what to
measure), and buttons that do it in the app: make or open the test project and the trial
design in `~/hardware-runs`, turn **Dry run** on and off, open the section of the panel
it names, make a test cut, or run `magiccraft devices` and show what it says. It shows
what the app sees now (the cutter, the material, the printer, its paper and ink), and
what passing looks like: choose **Passed**, **Failed** or **Skipped**. Tick what you've
done and write what it asks for in its boxes and tables; *If it doesn't pass* opens to
say where to look. Commands that need your password are there to copy into a terminal,
as the app doesn't run them. What you tick and write is kept as you go, and **Export…**
saves the checklist filled in, as Markdown in the checklist's own shape or as JSON.

### 1. Cards

Choose **Add cards** and paste a deck list. Most export formats work:

```text
4 Lightning Bolt
4x Counterspell
1 Sol Ring (C21) 263
1 Brazen Borrower // Petty Theft (ELD) 39 *F*
SB: 2 Pyroblast
```

A set code and collector number pick that exact printing. Without them Scryfall picks
one, usually the newest, and the card list marks it *default printing* (see
**Choosing printings** below). **Printing** in the Add cards dialog changes that
choice for every card the list leaves open: **Oldest** for each card's first set
printing, **Newest** for its latest, and **Regular frames only** passes over
showcase, borderless, extended art and full art printings. Both leave out promos and
Secret Lair drops, and are remembered for next time. Section headers (Deck, Sideboard, Commander…),
comments and blank lines are skipped. Double-faced cards get both faces.

**Links.** Paste a deck's address instead of its list:

| Site | Link looks like |
| --- | --- |
| Moxfield | `https://www.moxfield.com/decks/…` |
| Archidekt | `https://archidekt.com/decks/1234567/…` |
| MTGGoldfish | `https://www.mtggoldfish.com/deck/1234567` |
| Deckstats | `https://deckstats.net/decks/123/4567-name/` |
| TappedOut | `https://tappedout.net/mtg-decks/name/` |
| AetherHub | `https://aetherhub.com/Deck/name` |
| Scryfall | a deck (`https://scryfall.com/@user/decks/…`), a search (up to 500 cards) or a card |
| Cube Cobra | a cube (`https://cubecobra.com/cube/overview/…`) or a profile (`https://cubecobra.com/user/view/…`) |

The deck's own printings are kept where the site says which they are, the
sideboard and commanders come along, and maybeboards are left out. Decks must be
public or unlisted. Some sites turn away apps (Moxfield, and MTGGoldfish, Deckstats
and AetherHub, which check for a browser): the message then says so, and the site's
**Export** button gives a text list you can paste instead.

A Cube Cobra profile holds cubes rather than cards: choose **Find cubes** and click
the cube to import.

![A Cube Cobra profile's cubes in the Add cards dialog](docs/images/cubes-light.jpg)

**CSV card lists.** Choose **Open a list** in the Add cards dialog, use
**Import a card list file** from the command palette, drop a `.csv` or `.txt` file
onto the window, or paste the CSV. The app finds the columns by name, so exports from
Moxfield, Archidekt, ManaBox, Deckbox, Dragon Shield, TCGplayer, Cube Cobra and
Scryfall work, as do your own spreadsheets: a column called *Name* (or *Card name*)
is all it needs, with *Count* or *Quantity*, *Set code* and *Collector number* if you
have them. Commas, semicolons and tabs all work as separators.

**Search.** Type in the search bar at the top of the Cards panel (Ctrl+F) using
[Scryfall's syntax](https://scryfall.com/docs/syntax), like `t:goblin cmc<=2` or
`!"Lightning Bolt"`. Click a card to add it. Turn on **All printings** to choose a
particular printing.

![Scryfall search in the Cards panel](docs/images/search-light.jpg)

**Lists from a search.** **Add all**, beside the number of results, adds one of
every card the search finds (up to 500), or every printing when **All printings** is
on. Start a new project, search, add, and you have a list: say every common goblin
for a cube, with `t:goblin r:common`.

**Basic lands.** Tick **Skip basic lands** in the Add cards dialog to leave out
Plains, Islands, Swamps, Mountains, Forests and Wastes (snow-covered ones too) when
you have plenty of the real thing. The setting is remembered, and it applies to
**Add all** as well.

**Cards you own.** Choose **Import your collection…** in the Add cards dialog (or
from the command palette) and pick a CSV export from ManaBox, Moxfield, Deckbox,
Archidekt or the like, or a plain card list. Then **Skip cards I own** leaves out
the copies you have of each card: a deck with four Lightning Bolt, when you own two,
gets two proxies. Import it again to bring it up to date; *Forget your collection*
in the palette removes it.

**When the deck changes.** A project made from a deck link or a list file remembers
where it came from, shown at the top of the Cards panel. After you change the deck,
choose **Check for changes** there: the app looks at the deck again and lists the
cards added and the cards cut. Put the new cards in a project of their own to print
just those, usually one sheet, and bring the project up to date so it matches the
deck. It finds the cards the way it did the first time, with the same basic lands,
collection and printing choices.

**Tokens.** Choose **Add tokens** above the card list to add the tokens, emblems,
dungeons and the like your cards make, one of each, in the printing that goes with
each card. Tokens the project already has aren't added again. Cards from your own
images are skipped: there's no telling what they make.

**Empty spots on the last sheet.** When the last sheet isn't full, a note above the
card list says how many spots are empty, with three ways to fill them:

- **Tokens**: the tokens and emblems your cards make, as many as fit. The message
  says how many more there were.
- **Reprints**: the cards waiting in the *Reprints* project (see *Reprints* under
  Print), as many as fit. They move off Reprints, so they print once; undo in each
  project puts them back.
- **Copies**: spares of the selected card, to fill every spot.

They go after every other card, so no card already placed moves and no printed sheet
changes. The same three are in the command palette as *Fill the last sheet*.

**Exporting the list.** Choose **Export list** above the card list (or *Export card
list* in the command palette) and pick where it's going:

| For | Each line looks like |
| --- | --- |
| Moxfield, Archidekt, AetherHub | `4 Lightning Bolt (2X2) 117`, which keeps your printings |
| MTGGoldfish, TappedOut, Deckstats | `4 Lightning Bolt` |
| Cube Cobra | `Lightning Bolt`, once for each copy |
| CSV spreadsheet | `4,Lightning Bolt,2X2,117`, under a *Count, Name, Set, Collector Number* header |

**Copy** puts the list on the clipboard to paste into the site's import. **Save as…**
writes a file. Double-faced cards are listed once, by their front face. Tokens and
cards from your own images are left out, and the dialog says how many. The app reads
all of these back in, too.

![Exporting the card list for Moxfield](docs/images/export-light.jpg)

**Choosing printings.** After an import, a note above the card list says how many
cards got Scryfall's default printing. Click **Choose** there, or **Choose printings**
on the message after the import, to go through them one at a time: the Cards panel
shows every printing of the card, newest first, with the one in use outlined. Click a
printing to use it; the app downloads it and moves on to the next card. Filter by set
code, set name, collector number or year. Both faces of a double-faced card change
together, and **Undo** puts the old printing back. To change any card's printing,
use the layers button on its row, or **Printing** on the bar under a selected card.

![Choosing a printing of Lightning Bolt](docs/images/printings-light.jpg)

Or choose **Add images**, or drop image files onto the window. Select a card on the
sheet to change its copies or printing, replace its image or remove it.

**Playtest cards.** For a card that isn't printed yet, a spoiler or one you're
designing for a cube, choose **Make a card** above the card list. Give it a name, a
mana cost (`{2}{U}{U}` or just `2UU`, with hybrids like `{W/U}`), a type, rules text
(symbols like `{T}` in braces, a new line for each paragraph), flavor text,
power/toughness and, if you like, a picture for the art box. The preview shows the
card as it will print: a plain frame in the card's colours, with the text shrunk to
fit and *Playtest card* along the bottom. The pencil on its row changes it later.

![Making a playtest card](docs/images/playtest-light.jpg)

**Low-ink copies.** To try a deck out before printing it in full colour, choose
**Low-ink copy** above the card list. It opens a copy of the project, not yet saved,
with each card drawn as its text from Scryfall: name, mana cost, type line, rules
text and power/toughness (or loyalty), black on white with thin outlines and no art,
and the rules text as large as fits. A sheet of them takes about a twentieth of the
ink of the same sheet in colour. Both faces of a two-sided card are drawn and still
print back to back; split and adventure cards show every half. Your own images,
which Scryfall doesn't know, keep their pictures. Each card has the pencil to change
its text, like a playtest card.

![A sheet of low-ink cards](docs/images/low-ink.jpg)

**Several projects in one run.** With more than one project open, *Combine open
projects into a new one* in the command palette puts the cards of the ones you tick
into a new project, so a few decks share sheets instead of each leaving its last one
part empty. A card in more than one is there once, with its copies added up, and the
new project takes the first one's layout. `magiccraft a.mtgproxy b.mtgproxy` opens
several projects at once.

**With no internet.** Download a set, a Cube Cobra cube or the cards in a project
ahead of time, and you can add and print them where there's no internet. Choose
**Offline** above the card list (or *Download cards for offline use* in the command
palette, or **Cards for offline use…** in Settings), then one of:

- **A set**: find it by its name or code, like `mh3`, and click it.
- **A Cube Cobra cube**: paste its link and choose **Look it up**.
- **This project's cards**: the printings in the open project.

The dialog says about how much it will take before you start: a set of 300 cards takes
about 170 MB, or 480 MB for a set from before late 2023, whose images are bigger.
**Download** gets each card's Scryfall data and the images of both faces, and with
**The tokens they make too** ticked, the tokens, emblems and the like they make. A bar
shows how far it's got, and **Stop** stops it part way; what came is kept. Under
**Downloaded** is each download with its size and the day it came: **Update**
downloads it again, for cards added since and images that didn't come, and **Remove**
takes it away, with its images unless another download has them too.

On the command line, `magiccraft offline mh3` downloads a set by its code, and a cube's
link or a project file works the same way (`--no-tokens` leaves the tokens out). Run it
again to bring a download up to date, or to finish one that stopped.
`magiccraft offline` lists what's downloaded, and `--remove` takes one away.

When Scryfall can't be reached, the app uses what's downloaded: a pasted deck list or
card list file, a Cube Cobra link to a cube you downloaded, **Add tokens**, choosing
a printing, search, and card backs. It says so when it does. Cards that aren't
downloaded are listed by name, to add once you're online. Search without the internet
looks at names, sets (`e:mh3`) and types (`t:goblin`) only: a note above the results
says so, and which parts of the search it left out. The printings to choose from are
those downloaded, and say so too. A low-ink copy still needs the internet, for each
card's rules text. Downloads are kept apart from the cache, so deleting the cache
leaves them, and a project whose images went with the cache gets them back from the
downloads when it opens.

**Blurry images.** An image under 200 dpi at card size prints soft. The Cards panel
says how many cards have one, and marks each with a warning and its dpi, so you can
choose another printing or a bigger image. Scryfall's images have about 270 dpi; a
small picture from the web often has half that. `pdf` and `print` on the command
line warn about them too.

### 2. Print

- Pick the paper size and printer. Leave the registration marks at their defaults
  unless the cutter has trouble finding them.
- Under **Printer › Paper**, pick the paper you're loading. Use **+** to add a paper
  or card stock, give it a name and set its paper type; each paper keeps its own
  colour settings and measurement.
- **Paper type** lists the types your printer itself offers, as CUPS reports them.
  With Epson's own driver (ESC/P-R) each type includes the print quality, such as
  *Premium Presentation Paper Matte-High*, so **Quality** says it's set by the paper
  type. If a paper is set to a type the printer doesn't offer, printing stops with a
  message rather than printing on the printer's default settings.
- The Printer section shows each ink's level when the printer reports it, and warns
  when one is low, or when the printer is out of paper, jammed or stopped. It also
  warns when the sheets leave less room at the paper's edge than the printer needs
  (**Use** sets the printer margin to match), and, with a driverless queue, when the
  printer says it has another paper size loaded. A
  driverless (IPP Everywhere) queue reports levels once something has printed;
  Epson's own driver doesn't report them. Sheets always print in colour, whatever
  the queue's default.
- **Cost**: enter what a sheet of the paper costs, and what a set of ink costs with
  the page yield on its box, to see what printing the project comes to, in all and a
  card. The ink is an estimate from how much of each card image is coloured in
  (backs included), measured in the background.
- **Proxy mark**, under Sheet, puts a small white *PROXY* label at the bottom of
  every card: on its front, or on what prints behind it (its card back or back face),
  for groups that want proxies marked. It's saved with the project and shows on the
  sheet.
- Load card stock and choose **Print sheets** (Ctrl+P), or *Print this sheet* from
  the command palette. To print only some of the sheets, see *Sheets* below.
- Sheets always print at 100%: never "fit to page", because scaling moves every cut.
- Let the ink dry for a few minutes before cutting.

**Card backs.** Open **Card backs** in the Print panel and turn on **Print card
backs**. The standard Magic back is downloaded from Scryfall the first time, or
choose **My own** for an image of your own.

1. Print the fronts as usual and let them dry.
2. Turn the stack over and put it back in the tray. Set **Turn paper** to match how
   you turned it: **Side to side** like a page of a book, or **Top to bottom** like a
   notepad. Each back is placed behind its own card either way.
3. Choose **Print backs** (the message after printing the fronts offers it too), or
   **This sheet's back** for one sheet.

**Double-faced cards.** With **Double-faced cards on both sides** ticked (under
Sheet; on for new projects), a transform or modal double-faced card prints as one
card: its front on the front of the sheet and its back face behind it, so the proxy
turns over like the card. The Cards list shows the back face as *On the back of*
its front. Even with card backs turned off, those back faces still print with
**Print backs**, and the other cards' backs stay blank. Untick it to print each face
as a card of its own, for sleeves with opaque backs.

Backs are printed with the same bleed as the fronts, so a back that lands slightly
off still reaches the cut. Cut from the front, as usual. A saved PDF has each sheet's
back right after it, for printing both sides some other way.

**Lining up the backs.** Few printers put the second side exactly behind the first.
To measure yours, open **Back alignment** in the Print panel (it shows while backs
print), on the paper you print cards on:

1. Choose **Front** to print the test's front: a numbered cross near each corner.
2. Turn the sheet over the same way as for card backs, put it back in the tray, and
   choose **Back**. A small grid prints where each cross should be behind it.
3. Hold the sheet up to a bright light, or push a pin through the middle of each
   cross, and read where it lands on the grid behind it. Right and down are positive,
   and the small squares are 0.5 mm.
4. Enter the four readings and choose **Apply readings**. The app sets **Nudge
   right** and **Nudge down** under Card backs, and warns if the crosses disagree by
   more than a nudge can fix, as when the paper goes in at an angle. **Undo** in the
   message puts the old nudge back. Print the test again to check it.

**Sheets.** The **Sheets** section at the bottom of the Print and Cut panels lists
every sheet with three boxes: **Front** and **Back** are ticked as each side goes to
the printer, and **Cut** as the sheet comes off the cutter (one box, *Printed*, when
nothing prints on the backs). The ticks are saved with the project, so a run of 15
sheets can stop for the day and pick up where it left off. Click a sheet to show it,
or a box to change it, say after a jam spoiled a sheet the app sent.

To print some of the sheets, set **Print sheets** from and to, such as 9 to 15, and
choose **Fronts** or **Backs**. **The rest** fills in the sheets still to do: from the
first one whose front isn't printed (or, once every front is, whose back isn't) to
the last. Printing a front again starts that sheet afresh, so its back and cut boxes
clear. A sheet keeps its ticks while it prints the same: change a card on it, or the
layout, and its ticks go.

**Colour.** Inkjets on matte card stock usually print darker and duller than the
screen. Under **Colour** in the Print panel, **Brightness**, **Contrast** and
**Saturation** (−50 to +50) change the printed sheets but not the preview. To find
the right numbers, select a card with plenty of colour and choose **Colour test**.
It prints that card in every slot of one sheet, each labelled with its settings:
brightness goes up by 10 across a row and saturation by 15 down each row, and card 2
is how cards print now. Enter the numbers of the one that looks best.

**Measure colour (with a scanner).** For colour you can measure rather than judge,
choose **Measure…** under **Colour**. Measure once for each paper you print on:
inks sit differently on different stock.

1. **Calibrate the scanner's lamp** (optional, once for each paper). Lay a blank
   sheet of the paper over the whole glass, close the lid, and choose **Scan a
   blank sheet**. See *How the lamp is evened out* below.
2. **Print the colour chart.** Tick a few cards in the project that you own a real
   copy of: the same printing, not foil, with plenty of colour between them. The
   chart is one sheet with a reference card of colour squares, a check card printed
   with the paper's current settings, and a proxy of each ticked card.
3. **Scan the chart** once the ink is dry: the whole sheet on the glass, printed side
   down, lid closed. Scanning from the app turns off the scanner's automatic
   brightness and contrast, so every scan is made the same way, and asks for the most
   bits per colour the driver gives (16 where it can, for readings 256 times finer
   than 8). If you scan another way, turn those off, save a 16-bit PNG or TIFF if the
   software can, and choose **Open a scan…**.
4. **Scan the cards.** Choose **Cut it out** to cut the reference card from the chart
   with the Cameo (or cut it with scissors along its frame). Lay it on the glass with
   your real cards, any way up, and scan again. The reference card ties the two scans
   together, so the scanner can drift between them.
5. Choose **Measure**. The app evens out the lamp's light and reads every square
   relative to the paper's white. It fits a curve to each of red, green and blue,
   adjusts saturation, and then compares the proxies with the real cards. It reports
   what it found; choose **Use for (paper)** to keep it.

**How the lamp is evened out.** A flatbed like the ET-2980's has a contact image
sensor: a bar of LEDs and sensors that spans the glass's short side and travels down
its long side, one row of the scan at a time. So the app models the light the way it
arises:

- *Across* the glass, along the bar: the bar's own pattern (its LEDs, its ends fading),
  the same on every row.
- *Down* the glass: the lamp warming as it travels, and how far the sheet sits from the
  glass where the lid presses it. This kind of sensor loses light quickly where paper
  lifts.
- A small *twist* for what those two don't cover, such as one corner lifting more than
  the others.

Across and down are smoothing cubic splines. The bare paper round the chart's cards
(or the lid round cards on the glass) is enough to fit all three: its top and bottom
edges cross every point along the bar, and its sides run the length of the glass. The
blank-sheet calibration measures the across pattern far more finely, averaged over
every row, and each scan then measures only down and twist afresh. Without a
calibration, light that varies more than 8% over the glass is left alone, since that
much usually means the lid was open or the sheet wasn't flat; tick **Even out the
lamp's light, however uneven** to correct any amount. With one, any amount is evened
out. A calibration fits scans of the whole glass at any resolution, as the app makes
them; turn off any cropping in other scanning software.

Brightness, contrast and saturation still work on top of a measurement, for taste.
**Forget** drops the measurement. The chart and the result are kept with the paper,
so you can come back and scan later.

**Reprints.** If a card prints or cuts badly, select it and choose **Reprint** on
the bar under it. A copy goes into a project called *Reprints* (the message offers
to open it), to print and cut with the next batch, or to fill the empty spots on
another project's last sheet with **Reprints** above its card list.

### 3. Cut

**Test cut first.** A test cut tries the cutter, its connection and your blade
settings before anything is printed. It cuts one card outline 10 mm in from the
top-left corner of a blank sheet, with no registration marks to read and no
calibration applied.

1. Put blank paper or card stock in the top-left corner of the mat, square against
   the grid.
2. Choose **Test cut** under Cut › Cutter (or `magiccraft test-cut`). When
   asked, load the mat with the button on the Cameo.
3. Check the card came out cleanly. If it's still attached in places, add force or
   a pass. If it scored the mat deeply, use less.
4. Lay the cut-out on a real card: it should match the size and corners (63 × 88 mm
   with 3 mm corners for standard cards).

The test cut uses the project's card size, so open a project with poker or Japanese
cards to test those sizes. It's cut with the blade the Cut step names, in the holder
it names: choose the material first, and its blade is used (the Kraft blade in holder
2 for chipboard, say). If the cutter says another cutting blade is in that holder,
such as the Kraft or the rotary blade where the AutoBlade was expected, the test cut
is cut with that one, at its own force and speed, and the app says so. A pen there
still stops it before anything moves. For sticker paper, a **Test kiss cut** tries
the kiss cut instead (see Sticker sheets below).

**Cutting printed sheets.**

- Switch the Cameo on, with its USB cable plugged in or paired over Bluetooth (see
  Hardware). Its status shows in the Cut view and the status bar.
- Put the printed sheet on the cutting mat the way the preview shows it, with the
  black square at the top left, square against the mat's grid corner.
- Choose **Cut sheet 1**. When asked, load the mat with the button on the Cameo.
- The cutter reads the marks, cuts the cards and parks the blade. Unload the mat,
  load the next sheet, and repeat. Each sheet cut is ticked under **Sheets**, and the
  button moves on to the next one.

**Textured foil.** Grooves pressed into foil over the print catch the light the way
a textured foil card does. Open **Textured foil** in the Cut view and turn on
**Press a texture into foil**.

- **Gleaming gold** hammers the card's gold areas and picks out the shapes in its
  frame, like a gleaming gold card. **Textured foil** raises the art's shapes all over
  the card. Either is a starting point: choose how much of the art's detail to
  follow, a pattern with its spacing and angle, and where the grooves go (the whole
  card, its gold, the art box or the frame). The grooves show on the preview, with
  how long they take to press.
- Choose the foil. The steps under the settings follow your choice. There are three
  ways to put it on:
  - **Over the print**, a clear self-adhesive laminate smoothed over the printed
    cards, which show through it: **holographic** (a rainbow sheen), **sparkle**
    (tiny glints, like glitter or stars), **shattered glass**, **gold** (holographic
    with a gold tint, for gold frames), or **clear gloss** (no rainbow: only the
    grooves catch the light, like an etched foil). Print the sheet and let the ink
    dry, lay the laminate over the cards trimmed to keep it off the marks, press the
    texture, then cut the sheet without moving the mat.
  - **Printed on**: **metallic card stock** made for inkjet printers, or
    **holographic sticker paper** stuck whole onto plain card stock once it's
    printed. The pale parts of the art shimmer or turn holographic. Let it dry well
    first. The marks print on the shiny surface too, and the cutter's sensor may not
    read them there: try one sheet before a whole run.
  - **Under a clear sticker**: **gold** or **silver mirror card**, or **holographic
    card**, the size of the paper, goes in the mat's top-left corner, and the texture
    is pressed and the foil cards cut from the corner, with no marks. Then print the
    sheet on clear sticker paper, cut it as usual, and stick each card on its foil
    card with the edges lined up.
- Put a stylus (an embossing tool or an empty pen) in tool holder 2, and the blade in
  holder 1. Choose **Press the texture**: the cutter reads the marks (or starts from
  the corner) and presses the grooves.
- Leave the mat where it is and choose **Cut sheet**, or **Cut the foil cards** for
  stickers. The cutter reads the marks again and cuts the cards out.

Each foil starts with its own stylus force, speed and passes. Try them on a spare
piece first, with **Test press**: it presses a 30 mm square of the first card's
texture (where it has the most grooves) into a spare piece, 10 mm in from the mat's
top-left corner, with no marks to read and no sheet printed. For a laminate, smooth
it over a scrap of card stock; for the other foils, use a scrap of the foil. Enough
force dents the foil without tearing it. What you set is kept for that foil, and the
arrow beside **Stylus** takes it back to where it started. A laminate or
sticker paper on top makes the sheet tougher to cut, so for those the section offers
to cut the sheet as **Card stock, laminated** (a material of its own, deeper and
harder than card stock alone). That's for this project only, and kept with it: the
paper in the printer is still cut as its **Cut as** says for your other projects, and
the Material section says so, with **Cut as the paper is** to go back. The foil
cards under a sticker are cut as foil card stock. On the command line: `magiccraft
texture PROJECT --sheet 1 --look gold --foil holo-laminate`, `--test-press` for a test
press, and `magiccraft foils` lists the foils with their stylus settings.

**Blade starting points (AutoBlade).** Depth 7, force 30, speed 10 and 2 passes is
a careful start for 65–80 lb (175–215 gsm) card stock. For heavier stock raise the
depth to 8–10 and the force towards 33 (the maximum), and slow down. Always test on
a spare sheet first.

**Materials.** Rather than setting the blade by hand, choose what you're cutting under
Cut › **Material**: card stock of each weight, textured, glitter, foil and laminated
card stock, photo paper and more, each with its own blade, depth, force, speed and passes. The
built-in settings are starting points; change them for your stock and the change is
kept with the material (**Back to its starting settings** undoes it), or make a
material of your own from the blade settings with **+**. Link each paper to its
material with **Cut as** in the Print panel, and choosing the paper you print on
chooses how its cards are cut, unless the project has a material of its own (from
Textured foil, above). `magiccraft materials` lists them all.

**Stock.** To keep count of what you have, choose **Keep count** under Cut › **Stock**
with the material chosen, and say whether it comes as **Sheets** or **A roll**, and
how much is left: sheets, or the length left on the roll and its width. A paper's
sheets are counted the same way in the Print panel, under the paper. Each real cut
takes off what it used once it finishes: a sheet for each mat or tile, or from the
roll the length the cut reaches, with 10 mm at the start where it's fed in and 10 mm
below the cut where it's cut off (a piece cut off the roll for a mat is as long as
the material). Printing takes a sheet of the paper in the printer for each sheet's
front or each page; its back goes on the same sheet, and cutting printed sheets takes
nothing more. A dry run, a cut that's stopped or fails, and test cuts and test prints
take nothing. When you buy more, **I bought more** adds it to what's left. At or
below **Low at** (5 sheets or 500 mm unless you change it) the stock is running low:
the Material section says so under the material, its name in the list says how much
is left, and Home lists everything running low. Before a cut or a print, the app says
when the job needs more than is left, and goes ahead anyway, in case you have more
than you counted. **Stop counting it** (the ×) forgets the count.

**Cut history.** Every real cut is kept once it ends: when it started, the project or
design and its file, what was cut (a mat, tile, page or sheet, or the test card), the
material, each tool's holder, force, speed, depth and passes, how long it took from
choosing it to its end, and whether it finished, was stopped or failed (and why).
Prints are kept too, with the paper. Dry runs aren't. **Cut history** at the bottom
of the Cut panel shows this project's last three cuts, and **All cuts…** (or **Cut
history** under Recent cuts and prints on Home, or in the command palette) opens
them all, newest first, with **Only** this project to narrow them down. For each one:

- Type a note on how it went, such as *too shallow, try depth 8*. It's saved as you
  type.
- **Use these settings again** sets the blade and the other tools as they were for that
  cut, and puts them back into the material it was cut from. With another material
  chosen now, only that material gets them: choose it under Material to cut with them.
  The calibration and the mat stay as they are.
- **Open** opens the project or design at its Cut step, to cut it again.

**Export CSV…** saves every job as a spreadsheet, a row each, with the local date and
time. The history keeps the newest 1000 jobs.

### 4. Calibrate (once per printer)

Printers rarely put ink exactly where the PDF says, and feed rollers can stretch a
sheet slightly from top to bottom, so cuts can land a fraction of a millimetre off.
To correct that:

1. In the Cut view, open **Calibration** and choose **Print** (or save the PDF and
   print it at 100%).
2. Put the page on the mat as described above and choose **Cut**. The cutter
   cuts a short slit across each ruler of the five numbered targets.
3. At each target, read where the vertical slit crosses the **X** ruler and where
   the horizontal slit crosses the **Y** ruler, in millimetres. Right and down are
   positive; halfway between ticks is 0.25.
4. Enter all ten readings in the table and choose **Apply readings**. You can undo
   the change from the notification, or start over with **Reset calibration**.

The app fits the readings by least squares. A shift that's the same everywhere
moves every cut. If the targets disagree in a pattern, for example cuts drifting
lower down the sheet, it also corrects that stretch or skew, but only when the
pattern is clearly bigger than reading error. It then says how closely the targets
agree after correcting. If they still disagree by more than the bleed, cards may show
white slivers; the cause is usually a misread ruler, or a sheet that isn't flat and
square on the mat.

Cut the calibration sheet again to check: every reading should be close to 0. Each
sheet refines the last.

The calibration sheet is laid out on the open project's page: its paper, and its
registration marks as you've set them. On the command line, `calibration-pdf`,
`cut-calibration` and `calibrate` take `--project PROJECT` to do the same (give it to
all three); without it they use letter paper (or `--paper`) and the usual marks.

### 5. Designs of your own

Not everything has to be a card. **New design** (on Home, or Ctrl+Shift+N) opens a
canvas the size of the Cameo's mat, for paper crafts, vinyl, iron-on and stickers.

![A design on the 12 × 12 in mat, with the star selected](docs/images/design-light.jpg)

- **Add shapes** from the rail on the left, or with the keys 1 to 6: squares,
  circles, triangles, stars, hearts and lines. Each comes in a colour of its own, in
  the middle of the material.
- **The shape library**, under the shapes button on the rail, has a hundred more:
  basic shapes (rounded rectangles, semicircles, arches, rings, crescents, crosses,
  teardrops and more), arrows, hearts, stars and bursts, badges and labels, banners
  and ribbons, speech bubbles, frames, flowers and leaves, and holiday shapes.
  Search them by name, or pick a category, and click one to add it. While a design
  is open each is in the command palette too, and **Find a shape** opens the
  library. Arrows, rings, frames, crescents, crosses, scalloped circles, flowers,
  cogs, banners and speech bubbles keep their settings, so an arrow's thickness, a
  ring's width or a flower's petals can still be changed in the inspector, and
  sizing them draws them again rather than stretching them.
- **Templates**, under the box button on the rail (or **Templates…** in the command
  palette), make things to fold and glue at the size you type in:
  - a **tuck box**, measured inside, with a tab to glue down the side and a lid that
    tucks in at each end;
  - a **box with a lid**: a tray, and a lid a little bigger that slips over it, as
    deep as you like, each with corner tabs to glue inside the walls;
  - a **pillow box**, by its **Width** from side to side, its **Length** from end to
    end at its corners and its **Depth** in the middle: two faces side by side, with a
    tab to glue down the side, and a curved flap at each end of each face, folded in
    along a scored arc. The arcs follow from the size: each dips into its face half the
    box's depth, and the faces are as wide laid flat as takes the box to its width once
    they bow out, so the two flaps at each end meet in the middle of it and overlap. It
    can be about half as deep as it's wide at most (deeper, the arcs would be too steep
    to fold), and the section says how deep when it's more. Down the middle, where the
    ends curve in, it's shorter than its length by its depth. Glue the tab inside the
    far edge, then fold the flaps in at each end, one over the other;
  - a **gable box**, measured inside: its **Width** and **Depth**, the **Height** of its
    walls up to where the roof starts, and how far its **Handle** stands above the roof.
    The roof slopes up from the front and the back to meet at the handle, over ends that
    are triangles with three equal sides, so it slopes at 60° and is as long up its
    slope as the box is deep; a hole is cut through both halves of the handle in the
    same place, to carry it by. Each end has a flap on each slope, cut free of the roof
    beside it, that folds in under the roof. The bottom is glued flaps rather than a
    crash-lock bottom, whose flaps are glued to each other at angles while the box lies
    flat, a job for a machine: glued flaps fold in one at a time and press flat from
    inside. Fold in the sides' small flaps, then the back's, put glue on it and fold the
    front's, the whole bottom, over it. Looking at the outside, every fold folds away
    from you but the two where the roof meets the handle, which fold towards you;
    they're scored like the rest, as a shape of their own, **Gable box valley folds**.
    Glue the tab inside the far side first, and close the top by folding the ends' flaps
    in and bringing the handles together, held with a ribbon through the holes, or glued
    to close it for good;
  - a **box with a hinged lid**, measured inside, in one piece: the walls in a row with
    a tab to glue down the side, the same glued bottom as the gable box, and a lid on
    the top of the back, joined to it by a scored hinge, with a tuck flap at its front
    and a small flap on top of each side that folds in under it. The lid is two card
    thicknesses deeper than the box, so it closes over the tops of the back and the
    front and its flap folds down round the front's edge, behind it; card is taken to be
    0.4 mm thick, a little over heavy card stock's, so on thinner card the lid only
    closes a little looser. Glue the tab inside the far side, fold up the bottom, then
    close it by folding in the small flaps and tucking the lid's flap in behind the
    front;
  - an **envelope** for a card of a given size (A2, A6, A7, a 5½ in square, 3 × 4 in,
    or your own), with room to slide the card in, closing with a pointed, rounded or
    straight flap;
  - a **folded card**, its size folded, folding at the side like a book or at the
    top like a tent, with square or rounded corners;
  - **gift tags** with clipped or rounded corners and a hole for the string, as many
    as you like, in rows across the material;
  - a **cake topper**: your words in any font, welded to a bar along the line they
    sit on, with stakes to push into the cake (one on a small topper, two on a wider
    one). A font with heavy letters holds up best; dots that don't touch the rest
    (like an i's) are pointed out, as they'd come away as loose pieces.
  - a **deck box** for a deck of cards: their size (Magic's 63 × 88 mm, poker,
    Japanese small or your own), how many there are and the sleeves they're in
    (none, penny, standard or double-sleeved) give the size inside, with 2 mm to
    spare round the cards and room for five more. It's a tuck box, the cards standing
    up in it, or a box with a lid, the cards lying flat. When it's too wide for the
    material, a tuck box is turned if that fits, and a lid goes below its box. With a
    card project open, **Make a deck box for this deck** in the command palette makes
    one for its cards, at the project's card size, in a new design, printed with the
    deck's name and the art of its first card.

    Turn on **Print the front** and the box prints, then cuts. Type the **Name**: it
    goes across the top of the front in a bold face, as big as fits. Choose a card for
    the **Art** (the cards of the deck the box was made for are offered) and whether
    to take the art box of its picture or the top of the card, its name and all; the
    art goes under the name, as big as fits, and a picture with bleed of its own is
    allowed for. **Name too** puts the name on the spine as well, reading down it, or
    on the top flap, to read from the front (a box with a lid has its art and name on
    the lid). **Colour** is the colour the whole box prints in, past its outline by
    the bleed; the name prints in black or white, whichever shows on it. The box is
    cut round its outline and its folds are scored just as before, so fold it with
    the print outwards. It's laid out on the page the design prints, turned if it
    only fits that way. A tuck box too big for the page, as one for 60 sleeved cards
    is on Letter or A4, comes in two pieces: the front with one side, and the back
    with the other side and a glue tab of its own, to glue inside the free edge of the
    front's side. A box with a lid has its lid on a page of its own when the two don't
    fit on one. Every page prints in one go and is cut a page at a time.
  - **card dividers**, to sort cards in a box: one the size of a sleeved card for
    each label you type, a line each, with a tab on top. The tabs step across the top
    in three, four or five places, so they don't hide each other. **By colour** fills
    in Magic's seven (white, blue, black, red, green, multicolour and colourless), and
    a divider labelled with one of them prints in it: cream for white, gold for
    multicolour and grey for colourless. With a card project open, **Make card
    dividers for this deck** in the command palette looks its cards up on Scryfall and
    makes a divider for each of its sets, by name, in a new design; **By set** and
    **By colour** then switch between its sets and its colours. Without Scryfall the
    sets go by their codes. Dividers print, then cut: each prints its face, its tab
    and its label, and is cut round its outline. They're laid out in rows inside the
    registration marks of the page the design prints on (the project's Letter or A4
    paper, on a mat, when the material isn't paper already), and when they don't all
    fit they fill page after page, all added at once (see **Several pages** below).
  - **counters and tokens** to punch out and put on cards, round or rounded squares
    18 mm across to start with (8 mm at the least): +1/+1, −1/−1, poison, life,
    loyalty, energy, experience, charge, shield, stun, oil and lore counters;
    Treasure, Food, Clue, Blood and Map tokens; the monarch, the initiative, the
    city's blessing and day and night; and one of your own words. Choose how many of
    each, up to 99. Each prints in a plain colour with its name in words, as big as
    fits inside it (on two lines when that's bigger), and is cut round its edge:
    words and colours only, no game's artwork or symbols. Like dividers, they're laid
    out in rows inside the registration marks of the page, page after page.
  - a **jigsaw puzzle**, as many pieces across and down as you like (each at least
    10 mm each way), with round tabs that go in or out. **Tabs** sets how far they
    reach into the next piece, **Varied** how much their size, place and neck differ
    from one to the next, and **Shuffle** makes another puzzle from the same settings;
    the same settings always make the same puzzle. The pieces are cut as lines across
    and down the puzzle and a border round it, with square or rounded corners, so no
    edge is cut twice, and the border is cut last. With a picture selected (or **Make
    a jigsaw…** in its Picture settings), the puzzle is the picture's size and covers
    it: the picture prints, and the pieces are cut where it printed. Without one, it's
    for card that's printed already, or plain. Cut it from heavy card stock, or from
    chipboard with the Kraft blade: choose either under **Material** in the Cut step.
  - a **QR code** of any text or link, or a **barcode**: Code 128 for any text, or
    EAN-13 for a 12- or 13-digit number (type 12 and the check digit is worked out; a
    13th is checked), with its words under the bars if you like. **Correction** sets
    how much of a QR code can be scuffed or covered and it still reads: more makes
    more squares, and smaller ones. **Print, then cut** prints it black on white and
    cuts round the clear border a reader needs (4 squares wide round a QR code), as
    many as you like, laid out on the page like counters. **Cut from vinyl** cuts the
    squares or bars, those that touch joined into one outline, for you to weed out the
    rest; the section says how big each square is, and points out squares under 3 mm
    or bars under 1 mm as fiddly to weed. Stick it down with its clear border free.
  - a **monogram** of one to three initials, in any font with letters to cut round
    (in bold, when it has one). **Letters** sets them side by side, the middle of
    three (the surname's, typed second) bigger; **Framed** puts them in a circle,
    square, diamond or scalloped circle, as big as fits; **Split letter** cuts one big
    letter across its middle and puts a word, a name say, in the band, between bars
    that hold the two halves together. **Spacing** less than 0 overlaps the letters,
    and **Gap** less than 0 runs them into the frame (or the word into the bars), so
    it all cuts as one piece; the section points out a piece that would come loose.
    Untick **Weld into one piece** to keep the letters, and the frame, as shapes of
    their own, grouped.
  - **paper dice**: a d4, d6, d8, d10, d12 or d20, laid flat as a net to cut out, fold
    and glue. Size it by its **Height**, how tall it stands on a face (on a d4, from a
    face to the corner on top), or by its **Edge** (a d10's long edges, from its
    points); the section says how long its edges come out and how tall it stands. The
    net is worked out from the die itself, its faces joined by scored folds, with a
    glue tab on one of each pair of edges that meet when it's folded, put where it
    doesn't cover a face. **Numbers**: **Printed** prints them in black or white,
    whichever shows on the **Colour** you choose, and cuts each die out where it
    printed, laid out on the page like counters; **Pen** has the pen draw them, in
    Hershey Sans, before the folds are scored; **None** leaves the faces plain.
    Opposite faces add up to one more than the sides (1 and 6 on a d6, 1 and 20 on a
    d20), with 1, 2 and 3 going anticlockwise round the corner they meet at on a d6. A
    d10 is numbered 0 to 9, opposite faces adding up to 9 and the even numbers round
    one point. A d4 has each corner's number at that corner of the three faces that
    meet there, so the roll is the number on top. 6 and 9 have a dot after them on
    dice that have both. Make as many as you like, up to 30. Fold every scored line
    with the numbers outside, then glue the tabs inside, closing the last face over
    them.
  - a **cone or cylinder**, its side unrolled flat to cut out and roll up: a
    **lampshade** by the diameters round its top and bottom and its height, a **party
    hat** (a cone) by the diameter round its bottom and its height, a **cup sleeve**
    from the cup's measurements (across its rim and its base, and how tall it is) and
    how tall the sleeve is and how far below the rim it starts, or a **cylinder** by
    its diameter and height. Diameters are across the outside. A cone's side unrolls
    to part of a ring (of a circle, for a party hat) whose arcs are as long as the
    circles round its top and bottom, and a cylinder's to a strip as long as the circle
    round it; the section says how much of a ring it is and its radii. **Join** sets
    how the ends meet: an **Overlap**, the piece that much longer at its wide edge to
    glue under the other end, or a **Glue tab** along one end, its fold scored. Too big
    for the material, it's cut in as few pieces as each fit, turned to take the least
    room, each with its own overlap or tab, to join in a ring; when they don't all fit
    on the material together, turn on **A mat for each colour** in the Cut step and they
    go on as many mats as they need.
  - a **pop-up card**, cut in one piece that folds across the middle and stands open
    at a right angle, its top half the back and its bottom half the floor, with up to
    four pop-ups cut and scored across the fold, spaced evenly along it in order.
    **Size** is the card folded: how wide it is along the fold, and how tall from it.
    A **Box** (a parallel fold) is a strip between two cuts, folded up from the floor
    and over to the back: its **Height** is how high its top stands, and its **Depth**
    how far it stands out from the back. A **V-fold** is a slit across the fold with
    folds from its ends to the fold either side, so a beak pops out towards you: its
    **Width** along the fold, and its **Reach**, how far the slit goes each side of the
    fold, no more than half its width. **Picture or shape** stands the picture or
    shape you've selected on a box: it's moved onto the card at the **Height** you
    give, its bottom on the front of a box half as tall as it, and above the box the
    card is cut round it, so it rises as the card opens. A picture is cut round what's
    left with its background taken out, and prints; a shape is hidden, so it isn't cut
    out as well. A part of it that would stand clear of the box on its own is pointed
    out, as it would come loose. Each pop-up has to fold flat inside the card when it's
    shut, and the section says when one would reach past the edge. Valley folds are
    scored and mountain folds cut in dashes, so you can tell them apart, and the cuts
    and mountain folds show a shade darker than the card: with the side that faced up
    as it was cut towards you, fold the valleys towards you and the mountains away,
    then shut the card with the pop-ups inside and press it flat. **Cover** adds a
    plain folded card 3 mm bigger at its edges, its fold in line with the card's, to
    glue the card into round its edges, clear of the pop-ups, hiding the holes they
    leave.
  - a **shadow box**: the picture you've selected in layers of card to stack in a box,
    with spacers between them, so its parts stand at different depths. **Box** is the
    size inside the box, which each layer and spacer is cut to. The picture covers the
    opening in the frame, cropped to fill it, as it shows (turned or stretched), and is
    split by how dark it is into as many tones as there are **Layers**, 2 to 8: the
    back layer is whole, and each layer in front keeps only the parts at its tone or
    nearer, so each is less of the one behind. **Nearest** sets whether the **Dark
    parts** or the **Light parts** come nearest; a background you've taken out is at
    the back. Every layer has a **Frame** round its edge to stack and glue by, and a
    part that isn't joined to the frame is joined to it by a straight bridge as wide as
    **Bridges**, so nothing falls out; card too thin to cut, specks and pinholes are
    left out. **Spacers** sets how many frames, as wide as the layers', go between
    each two layers to hold them apart. The pieces are named with their numbers from
    the back, in the order they stack, spacers and all, and **Numbers** has the pen
    write each one's number in the top of its frame. Each layer is shown in the colour
    the picture is where it's the layer in front, so turn on **A mat for each colour**
    in the Cut step to cut each from a card of its own (the spacers go together).
    Adding them hides the picture, so it doesn't print; show it again to make them
    again.
  - **papercraft from a 3D model**: an OBJ or STL file (text or binary STL) unfolded
    into flat pieces to cut, fold and glue. **Open a model…** in the section, or
    **Unfold a 3D model…** in the command palette, opens one; so do the import button
    on the rail, dropping it on the window and opening it with MagicCraft. Until you
    open one, it's a little house. **Size** is how long the model's longest side comes
    out. Triangles that lie flat together are joined into one face, and the faces are
    unfolded into as few pieces as they go without overlapping: each piece grows face
    by face across its longest edges, and a face that would land on another starts a
    piece of its own. Every edge is either a fold or a cut edge with a glue **Tab** on
    one side (as deep as you set, smaller where there's no room, none where even that
    won't fit), and the same number on both sides, to glue the tab under the edge
    numbered like it. A number that reads as another upside down has a dot after it
    (6. and 9.). Each piece has its number in the middle of its biggest face. A model
    of more than 600 faces, even with its flat parts joined, is turned away, with a
    word to make a simpler version of it. The section says how many faces and pieces
    there are and how many edges to glue.

    **Numbers** printed: each piece prints in the **Colour**, its tabs a shade darker,
    its mountain folds dash-dotted and its valley folds dashed, with the numbers on;
    then it's cut round where it printed and its folds are scored. The pieces are laid
    out in rows inside the registration marks of the page, page after page, each
    turned square to its edges, or the way it fits. **Drawn with a pen**: for plain
    card, the pieces are laid out across the material, their numbers and valley folds
    drawn with the pen (in Hershey Sans), then cut, every fold scored. Fold mountain
    folds away from you, with the outside of the model (the print) outside, and
    valley folds towards you.
  - a **quilt block**'s pieces, to cut from fabric: a half-square triangle, flying
    geese, square in a square, log cabin, four-patch, nine-patch, hourglass, rail
    fence or pinwheel, at the **Size** it comes out sewn (4 in to start with; flying
    geese are half as high as they're wide), as many blocks as you like. Each piece
    is cut the seam **Allowance** out from its sewing line (1/4 in to start with, or
    3/8 in, 5/8 in, 15 mm or your own), its corners drawn out to points, so the
    pieces sewn with that allowance make the block exactly its size: a half-square
    triangle comes out as the usual rule cuts it, from a square just under ⅞ in
    bigger, cut across. The pieces are in the colours of their fabrics (**Light**,
    **Dark** and, for log cabin and rail fence, **Accent**, each a colour you
    choose), laid out in rows across the material, each fabric's together and each
    piece turned to lie wider than it's tall, which keeps its straight edges on the
    grain. **Draw the sewing lines with the pen** draws each piece's sewing line on
    it. The section says how big a block comes out and how many pieces of each fabric
    there are. Unlike the other templates, the pieces keep their colours when they're
    added, so **A mat for each colour** in the Cut step puts each fabric on a mat of
    its own.
  - a **life counter** that spins down: two discs, printed and then cut out, joined
    through their middles with a brad (the holes are 3.2 mm, ⅛ in, as a brad's hole
    punch makes). The back disc has the numbers round its edge, **1–20**, **1–40** or
    **Other**, a range of your own (up to 60 numbers), evenly spaced, each turned to
    read the right way up when it's in the window. The front disc is a little smaller,
    so the back one's edge, with grip lines printed on it, shows all round to turn it
    by; it has a window that shows one number at a time, and a pointer to it. **0–99**
    makes two back discs, the tens and the units, side by side under one front with a
    window over each. **Size** is how big the back disc is across (100 mm to start
    with, 60 to 250 mm); the numbers are as big as the window lets them be while it
    shows only one, and when that's too small to read the section says so. The numbers
    print in black or white, whichever shows on the **Back** colour, and the window's
    frame and pointer likewise on the **Front** colour. Select a picture of your own
    first to put it on the front, as big as fits. The pieces are laid out inside the
    registration marks of the page; push the brad through the middle of the front,
    then the back, and open its legs behind.

  The section says how big it comes out and warns when that's bigger than the
  material. **Add** puts it in the middle of the material in one colour (the lines the
  pen draws on papercraft keep the pen's ink), each piece grouped with its folds,
  which are scored; folds show on the mat as dashed lines a shade darker than the
  piece. Once added it's shapes like any other: to change the size, add it again.
- **Add text** with the T on the rail (or the T key), and type straight away. Any font installed
  on your computer can be used (search for it by name), in bold or italic where the
  font has them, with its own kerning and ligatures. Set the font size, the space
  between letters and between lines, line the lines up left, centre or right, and
  curve the text round a circle, arching up or sagging down. Double-click text on the
  mat to change its words. **Into letters** makes a shape of each letter, grouped, to
  move them about on their own; **Into a shape** keeps the outline as it is, so the
  design looks the same on a computer without the font. A font that isn't installed
  is pointed out, and Inter (which comes with MagicCraft) stands in for it. The
  **Hershey** fonts come with MagicCraft too, listed with the others: Hershey Sans,
  Serif (with italics) and Script, each with a bold. They're single-line fonts, each
  letter a few strokes rather than an outline, for drawing with a pen.
- **Text along a path**: select a text and the shape for it to follow (Shift-click
  both), then press **Put the text on the path** in the inspector, or find it in the
  command palette. The text is set along the shape's outline, each letter turned to
  the way the outline runs there: round the top of a circle, round a heart, or along
  a wave drawn with the pen. **Along** is how far along the outline the text starts,
  as a percentage, or where its middle goes when it's **Centred**; **Side** has the
  letters stand on the outline, have it through their middles or hang from it; and
  **Flip to the other side** runs them the other way, on the outline's other side.
  Font, size and spacing work as they do for any text. The text keeps its own copy of
  the outline, so the shape can be moved, hidden or deleted without changing it.
  Round a closed shape the text carries on past where the outline starts; text longer
  than an open line is pointed out, and the letters past its end carry on straight.
  **Off the path** makes it straight text again, where it is, and **Into letters** and
  **Into a shape** keep the letters where they are along it.
- **Make one for each line…**: for place cards, name tags or jar labels, select the
  design (a text, or a tag with its words grouped on it) and press **Make one for each
  line…** in the inspector. Paste or type a list into the box, or **Load a file** (a
  text file, or a spreadsheet saved as CSV), and you get a copy for each line that
  isn't blank. How a line fills in the words is said in the box: with one text, the
  whole line takes the place of its words; with several, the line is split at tabs,
  or else at commas, and the parts fill the texts in turn, top to bottom and left to
  right. For more say, put `{1}`, `{2}` and so on in the words for the line's first,
  second and later parts, or `{name}` for the part under the heading "name" in the
  list's first line (which then makes no copy); a text with none of these stays as it
  is. A text left with no words is left out of that copy. Each line's words sit on
  the same baseline, lined up as the text is. The copies go in rows from the top-left
  corner of the material, **Gap** apart, clear of any other shapes, each one grouped,
  in place of what you selected, as one step to undo. When there are more than fit,
  the box says how many do: from the roll it's made longer to fit them all, and with
  a mat for each colour the rest go on more mats when they're cut (untick the box to
  leave the last lines out instead); on a single mat the last lines are left out.
  Words that run past the shape they're on are pointed out by line, or, with **Make
  words smaller where they'd run past their shape**, made smaller to fit it.
- **Edit points**: double-click a shape, or press **Edit points** in the inspector,
  to change its outline point by point. Its points show on the mat, and the selected
  ones show the handles that bend the curves either side of them. Drag a point to
  move it (Shift-click or drag a box round several to select them, and the arrow
  keys nudge them) and drag a handle to bend its curve: a smooth point's handles
  stay in line, and Alt moves one on its own. Click the outline to add a point there,
  drag it to bend it, and press Delete or Backspace to take the selected points out.
  The bar under the shape makes points **corners** or **smooth**, the lines between
  them **straight** or **curved**, **splits** the outline at a point (a loop opens
  there, a line breaks in two) and **joins** two end points (closing a line, or
  making two lines one). Press Escape, or click away from the shape, when you're
  done. Any shape but a picture can be edited: a square or a star becomes an outline
  of its own, where it was, once you change it, and text is turned into a shape
  first.
- **Draw with the pen or freehand**, from the tools at the top of the rail (P and
  F). With
  the **pen**, click to put down a corner, or drag to put down a smooth point and
  pull out the handles of its curve. Click the first point again to close the shape,
  or press Enter or double-click to finish it as a line; Backspace takes back the
  last point, and Escape lets go of the shape you're drawing. Points snap to the
  other shapes, the material, the grid and the shape's own points, as shapes do when
  they're moved (hold Alt not to snap). With **freehand**, drag to draw: the stroke
  becomes a few smooth curves that keep close to it, with a corner wherever it turns
  sharply, and a closed shape when it ends where it started. Each new shape is
  selected, in the design's next colour, and the tool stays on to draw another;
  press Escape, V, or the arrow at the top of the rail, to go back to selecting.
- **Import SVG and DXF files** with the import button on the rail, by dropping
  them on the window, or by opening them with MagicCraft from your file manager. An
  SVG comes in a shape for each path (and its text as outlines), in its own colours,
  at its own size, and where its page puts it when that's on the material. A DXF
  comes in a shape for each layer, in its units (millimetres when it has none), in
  the middle of the material: lines, polylines with their arcs, circles, arcs,
  ellipses, splines and blocks. Lines and arcs that meet end to end are joined into
  whole outlines, so they cut as shapes rather than as loose pieces. Outlines that
  don't close are cut as lines.
- **Import PDF, Illustrator and EPS files** the same ways. A PDF page comes in at
  its true size, where the page puts it: a shape for each path, in its fill colour
  (or its line's, when it's only a line), through every move, turn and scale the
  page makes, and pictures on the page (JPEG, or plain pixels) as pictures to print,
  where they are. When the file has more than one page, a box shows each page with
  what's on it, to choose the one to import. Illustrator files (`.ai`) are read the
  same way when they're saved with **Create PDF Compatible File** ticked, as
  Illustrator saves them unless it's unticked. EPS files, and Illustrator files from
  before Illustrator saved PDFs, are PostScript, which MagicCraft reads through
  Ghostscript (`ghostscript` on Debian, Ubuntu, Fedora and Arch); without it, it
  says so, and you can save the file as PDF or SVG instead. Text that isn't outlined
  is only letters in a font, so there's no outline to cut until something draws it:
  Ghostscript draws it into outlines when it's installed, and otherwise it's left
  out, and the import says so. To be sure of it, outline the text before saving
  (**Create Outlines** in Illustrator, **Object to Path** in Inkscape). Pictures of
  other kinds (JPEG 2000, fax and JBIG2) are left out, and the import says how many.
  A file that needs a password to open has to be saved without one first.
- **Add pictures**, PNG or JPG, the same ways: the import button, dropping them on
  the window while designing, or opening them with MagicCraft. A picture comes in at
  the size its pixels per inch give it (150 to the inch when it doesn't say), made
  smaller if it wouldn't fit on the material, and the inspector warns when it's so
  big it may print blurry. It's kept inside the design file, so the design doesn't
  need the picture beside it. **Background** takes the background out: **Edges**
  clears the colour round the picture's edges, as far in as it reaches, and
  **Colour** clears one colour wherever it is (one of the picture's own, or any
  other), each with a tolerance for colours close to it. The picture itself is kept
  as it was, so the background can always be brought back.
- **Trace a cut outline** round a picture: round its dark parts (darker than a
  lightness you choose), round a colour, or round its shape once the background is
  out. **Detail** keeps smaller specks and follows the picture more closely,
  **Smoothing** rounds the outline into curves while keeping its sharpest corners,
  and **Outer edge only** leaves out holes. The outline shows in pink on the mat as
  you go; **Make the cut outline** adds it as a shape just behind the picture,
  grouped with it. Pictures print rather than cut, so the Cut step shows them dashed
  and marked "Printed, not cut".
- **Scan a drawing** on the printer's scanner, to cut what you drew by hand: the scan
  button on the rail, or **Scan a drawing…** in the command palette. Draw in dark ink
  on white paper, lay it face down on the glass, close the lid and choose **Scan**, at
  150, 300 or 600 dpi. The rest of the glass is cropped off, and what's traced shows
  in pink over the scan as you change the settings: **Darker than** sets how dark a
  line has to be, measured against the paper, so grey paper or a dim lamp makes no
  difference; **Cut round** every part, holes and all, or only the outside of each;
  **Specks** leaves out dust and grain smaller across than it, and fills in holes as
  small; and **Smoothing** rounds the outline into curves. **Add to the design** puts
  it in the middle of the material at its true size, worked out from the scan's
  pixels to the inch, so a circle drawn 3 cm across cuts 3 cm across. With **Keep the
  scan as a picture** the scan comes too, to print and then cut round, with the
  outline just behind it, grouped. **Open a scan…** takes a PNG or JPG scanned another
  way instead, sized by the pixels to the inch it says (or the resolution chosen, when
  it doesn't say). Scans are kept in `~/.local/share/magiccraft/scans/`. Scanning
  needs SANE's `scanimage`, as measuring colour does.
- **Layers of vinyl, a colour each**, from a picture: a logo, a cartoon or card art
  made into a layered decal. Its colours are flattened to as many as you choose, 2
  to 8 (the background left out once it's taken out), and listed with how much of
  the picture each covers. Leave a colour out and its pixels go to the nearest colour
  kept; merge one into another to cut them as one; move a layer up or down. Layer 1,
  at the bottom, is the colour covering the most unless you choose otherwise.
  **Stacked** layers each go under the pieces of the layers above that sit on them,
  reaching the **overlap** (half a millimetre to start with) past their edges, so no
  gaps show if a layer goes down a little off; **side by side**, each colour is only
  where it is. Pieces smaller than **Smallest** go to the colour round them, and
  **Detail** and **Smoothing** are Trace's. Each layer shows on the mat in its colour
  as you go. **Make the layers** adds a shape for each, in its colour and named after
  it ("Layer 1, dark blue"), grouped with the picture, which is hidden rather than
  deleted, all as one step to undo. With the layers selected, one click turns on **A
  mat for each colour** and **Marks to line up the layers**, to cut each from vinyl
  of its colour and stack them. The same picture always gives the same colours and
  layers.
- **Draw it with the pen**, from a picture (a photo, say): select it and open **Draw
  it with the pen** in the inspector (or **Draw the picture with the pen** from the
  search box). It's made into lines for a pen to draw over the picture, at its size,
  more of them where it's darker. **Hatching** draws straight lines in 1 to 4
  **Directions**: every fourth line where it's light, then every second, then all of
  them, and the next direction across them as it gets darker. **Dots** (stippling)
  puts dots closer together where it's darker, each a small circle the pen goes
  round, taken in the order that goes from each to the nearest. **One line** goes
  through points placed like the dots, from each to the nearest and then shortened
  where it crosses itself, and is drawn without lifting the pen. **Spiral**
  winds one line out from the middle, wiggling more where it's darker; it's round,
  as big as fits in the picture. **Detail** sets how close the lines and dots get
  where it's darkest, from just over the pen's width to a few times it, **Pen width**
  is the width of the line your pen draws (0.5 mm to start with), and **How dark**
  draws the middle tones darker or lighter. What's taken out of the picture's
  background stays white. The lines show on the mat over the picture, the width
  your pen draws them, with how many there are, how long, and about how long the pen
  takes over them at the pen's speed (under Pen in the Cut step). **Make the pen
  drawing** adds them as one shape set to Draw with a pen, named after the picture,
  and hides the picture so it isn't printed under them, as one step to undo. Very
  fine settings on a big picture are kept to 20,000 dots, 6,000 points for one line
  or 40,000 lines, and it says so.
- **Select** by clicking, Shift-click to add to the selection, or drag a box over
  shapes. Drag to move. Drag a corner to size (hold Shift to stretch freely), a side
  to stretch one way, and the round handle above to turn (Shift turns in steps of
  15°). The arrow keys nudge, further with Shift.
- **Snapping**: moving and sizing snap to the grid and to the edges and middles of
  other shapes and of the material, with a guide showing what lined up. Hold Alt to
  place freely, or turn snapping off under Mat.
- **Guides**: drag from the top ruler onto the mat for a guide across it, or from
  the left ruler for one down it; the position shows as you drag. Shapes, points and
  the pen snap to guides as they do to other shapes. Drag a guide to move it, or back
  onto its ruler to take it away. Under Mat, **Show the guides** hides them and shows
  them again, **Lock the guides** stops them moving, and **Clear the guides** takes
  them all away. Guides are saved with the design but never cut, printed or
  exported.
- **The inspector** shows the selection's position, size (with its proportions kept
  or not), turn and colour, and what its kind of shape has: a rectangle's corners, a
  polygon's sides, a star's points, an arrow's thickness, a flower's petals.
- **Arrange**: line shapes up by their edges or middles, space three or more evenly,
  and put them in front or behind. A single shape or group lines up with the
  material.
- **Group** shapes (Ctrl+G) to move and size them as one, and **Ungroup** them with
  Ctrl+Shift+G. Duplicate with Ctrl+D. Copy and paste go through the clipboard, so
  shapes can go from one design to another.
- **Combine** two or more shapes into one, from the inspector. **Weld** joins
  overlapping shapes into one outline, with no cuts left where they overlapped:
  letters of a script font into one word, say. **Unite** joins them too,
  **Subtract** cuts the shapes on top out of the bottom one, **Intersect** keeps
  only where they all overlap, and **Exclude** leaves that out. Weld is for good;
  what the other four make can be taken apart again with **Uncombine**, even after
  it's been moved, turned or sized. **Slice** cuts two overlapping shapes into their
  separate pieces (what's left of each, and the overlap), or a shape in two along a
  line drawn across it. A group counts as one shape; a group on its own combines its
  shapes with each other. Text works too, by its letters' outlines. Each new shape
  takes the colour that showed there, and the place in the layers of the shape it
  came from.
- **Offset** draws a new outline a set distance outside the selection (or inside
  it, with a distance below nothing), with round or sharp corners: a border round a
  sticker, or a shadow layer behind a word. With several shapes selected it makes
  one outline round them all, joined where they come near each other, or one for
  each. The offset goes behind the selection in a colour no other shape has, so it
  stands out. A line gets a band round it, as wide on each side as the distance.
- **Stencil** holds the middles of letters on, so they don't fall out when you cut
  a stencil: the middle of an O, an A or a 4, or a hole in any shape. With shapes or
  text selected that have middles, the inspector shows how many there are and a
  picture of the result. Set how wide the bridges are (1.5 mm to start with), one or
  two to each middle (with two an O is cut as a left and a right half, with one as
  a C), and their angle (upright to start with). **Add the bridges**
  replaces the selection with its bridged outline in one step, text included; a
  middle inside a middle is held on too, and shapes with no middles are left as they
  were.
- **Seam allowance** makes a pattern piece for fabric. Draw or import the piece as
  it's sewn, select it, and choose **Add the seam allowance** under **Seam allowance**
  in the inspector (or **Seam allowance** in the command palette). The piece is cut
  exactly the **Allowance** out from its outline, all the way round: 1/4 in, 3/8 in,
  5/8 in, 15 mm, or your own. Its corners are drawn out to a point, the sharpest
  squared off. The outline itself stays as the sewing line, drawn with the pen,
  unless you untick **Draw the sewing line with the pen**, when it's taken away.
  **Notches**, a small V cut into the allowance or a slit, go in the middle of each
  straight side long enough for one (with **In the middle of each side**),
  and wherever a line selected with the piece crosses its outline: draw a short line
  across the edge where you want one to match the pieces up by, and it's used up for
  the notch. A notch goes half the allowance in (between 1.5 and 6 mm), never to the
  sewing line. The **Grain line**, drawn with the pen with an arrow at each end,
  runs up and down the mat (**Lengthwise**: lay the fabric with its selvage that
  way) or across it at 45° (**Bias**). **Cut 2, the second mirrored** adds a second
  piece beside the first, flipped left for right, for the other side of a garment.
  Each piece is grouped with its sewing line, grain line and notches, the piece to
  cut behind them in a colour of its own, and it's all one step to undo. Cut it from
  **Cotton fabric** with the rotary blade.
- **Contour** leaves out some of the separate outlines a shape is drawn with: the
  hole in a letter, to fill it in, or one piece of an imported drawing you don't
  want cut. Select the shape and click the piece in the picture under Contour in
  the inspector; pieces left out are dashed there, and clicking one again (or
  **Show all**) brings it back. What's left out isn't drawn, cut or combined, but
  the shape keeps its size and place, so nothing moves when a piece comes back.
  Text keeps what's left out through changes of size, spacing and curve, and when
  it's turned into letters or a shape; other words start with every piece shown.
- **Warp** bends a shape as a whole, from the inspector: **Arch** bows it up in the
  middle (or down, with a bend below nothing), **Bulge** swells it out top and
  bottom, **Pinch** draws its sides in, **Wave** sends it up and down from side to
  side, **Flag** ripples it more and more from the left, and **Rise** lifts it from
  left to right. Bend sets how far, from -100% to 100%. The shape underneath doesn't
  change, so the warp can be changed or taken off whenever you like; warped text is
  still text, bent as a word, and keeps its warp when it's turned into a shape (as
  letters, each keeps its place in the bend). Straight sides bend smoothly too.
- **Repeat** makes copies of the selection, from the inspector (or **Repeat the
  selection…** in the command palette). **In a grid**: set the columns and rows, and
  how far apart they are, as the gap between one copy's edge and the next or the
  distance from middle to middle (a gap below nothing overlaps them). **Move every
  other row across by half** lays them like bricks, or hexagons in a honeycomb.
  **Round a circle**: set how many, the radius, and where on the circle the
  selection is (0° at the top, going clockwise); each copy is turned to face
  outward, or keeps the selection's turn. **Round its own middle** turns the copies
  about the selection itself, with no circle between them: petals into a flower, a
  line into a star. Go all the way round, or along an arc of so many degrees for a
  wreath or a border. The copies show in pink on the mat while the section is open;
  **Make the copies** adds them as shapes, grouped with the selection, in one step
  to undo. Several shapes, or a group, repeat as one.
- **Symmetry**, for mandalas and snowflakes: the snowflake on the rail (or S) turns
  it on and off, and the **Symmetry** section of the inspector sets it. Set how many
  copies go round the centre, from 2 to 24, and whether each is mirrored too, as in a
  kaleidoscope: 6 mirrored makes a snowflake. While it's on, faint lines out from the
  centre show the sectors, and the centre is a small blue circle. It starts in the
  middle of the material, or of the selection when something's selected as you turn
  symmetry on; drag it with the select tool (it snaps as shapes do, and the pen's
  points snap to it), type where it goes, or put it back with **Middle of:
  Material** or **Selection**. Draw with the pen or freehand and every
  copy shows, fainter, as you draw; when you finish, the copies are made with what
  you drew. A shape from the rail (1 to 6) goes out from the centre into the first
  sector, as far as its copies need to only just touch, and round it; text doesn't
  repeat. **Make symmetric copies of the selection** (in the section, or the
  command palette) copies shapes already drawn round the centre: turned into each
  sector, and, mirrored, each with a twin reflected across its sector's line. A copy
  that would lie on another isn't made, so a heart straight above the centre isn't
  cut twice. The copies are grouped with the selection, or, with **Copies:
  Welded**, welded with it into one outline with no cuts where they overlap, as a
  snowflake is cut (lines have no inside, so they're grouped). Either way it's one
  step to undo. Symmetry and its centre are saved with the design.
- **Export the design** to use it in another program, with the export button on the
  rail (or **Export the design…** in the command palette). Choose the whole design
  or only the selection, and the kind of file, or type the file's name with the
  extension you want. **SVG**: each shape a path in its colour, at its real size on
  a page the size of the material, named as it is in the design; cut shapes are
  outlines, folds dashed, pen lines thin, and printed shapes filled; text goes as
  its outlines, and pictures go in as they are. **DXF**: the outlines as lines, in
  millimetres, on a layer for each colour (pictures have no lines, so they're left
  out). **PDF**: a page the size of the material with the design on it as it looks
  on the mat. **PNG**: a picture the size of the material at the resolution you
  choose (300 dpi unless you change it), on a clear background. An SVG or DXF
  imports back into MagicCraft at the same size, an SVG in the same place.
  Patterns over printed shapes are only in the PNG. On the command line:
  `export DESIGN.mcdesign OUT.svg`.
- **Layers** lists every shape, the topmost first, with groups together. Hide a
  shape to leave it out, or lock it to keep it where it is. Attached shapes (see
  below) have a link beside them.
- **Nesting** fits shapes close together to waste as little material as possible:
  **Nest the selection** under Nesting, or **Nest all shapes** with nothing selected.
  Shapes are fitted by their own outlines, not their boxes, so a triangle nests
  against another turned round, and small shapes can go inside the holes of big
  ones. Groups move as one, and locked shapes stay where they are. Set the spacing
  to keep between pieces and from the edges of the material, and whether pieces may
  be turned: not at all, in quarter turns or in eighth turns. Nesting shows how much
  of the material the design takes from its corner, and one undo puts everything
  back.
- **Action**, in the inspector, is what the cutter does with the selected shapes:
  **Cut** them out, **Score a fold** along them to fold the card neatly, **Draw with
  a pen** along them, or **Perforate** them: cut in dashes with uncut bridges
  between, short ones to tear along (**Perforated**) or longer ones (**Dashed**), or
  any lengths you like. The dashes are spread evenly, all the way round a shape, and
  a line starts and ends with a cut. A fold shows dashed on the mat, a pen line
  thin, and a perforation in the very dashes that are cut.
- **Fill**, for a shape drawn with a pen, shades its inside with pen lines as well as
  drawing round it: set how far apart the lines are (0.6 mm to start with, about
  what a fine pen draws, so they shade evenly), their angle across the mat,
  **Crosshatch** for a second set at right angles, and whether the **Outline** is
  drawn too. Holes and the middles of letters stay empty. The canvas shows the lines
  thin, as the pen draws them.
- **Rhinestone template**, in the inspector (or **Make a rhinestone template** from
  the search box), turns the selected shapes into holes for rhinestones: choose the
  stones (SS6, 2 mm, to SS30, 6.4 mm), the space between them, and whether they go
  along the outline or in rows across the inside. The holes are 0.2 mm wider than
  the stones and evenly spaced, never crowding round sharp points; the shape itself
  is hidden, so only the holes are cut. Cut them with the blade, or punch them with
  the punch tool, in template material.
- **Mat**: 12 × 12 or 12 × 24 in, the size of the material on it (Letter, A4,
  12 × 12 in and others, or your own), and millimetres or inches. Or **Roll**, to
  cut from the roll with no mat: up to 13 in wide and 3 m (118 in) long, as much as
  a Cameo 5 feeds, and the canvas is as long as the material.
- **Cut in tiles**, under Mat, for a design bigger than the material: it's cut a
  tile the size of the material at a time, each tile overlapping the next by as much
  as you set. The tiles show on the mat, numbered, with their overlaps shaded. Shapes
  that cross a tile's edge are cut exactly at it, so the parts meet. Join the tiles
  with **Marks**, numbered crosses cut in each overlap on both tiles to lay one over
  the other, or with **Tabs**, where a shape across a seam is cut cleanly along the
  middle of the overlap on the later tile and keeps the rest as a glue tab on the
  earlier one.

Designs save as `.mcdesign` files, with undo, tabs and crash recovery like any
project.

**Cutting a design.** Put the material in the top-left corner of the mat, square
against the grid: that corner is where the cutter measures from. In the design's
**Cut** step the mat shows every cut numbered in the order it's made, with the moves
between them dashed. Cuts inside a shape go before the shape itself, so a piece
never comes loose before its holes are cut, and the nearest cut is always next.
Choose **Cut the design** and load the mat when asked. A shape off the mat is
caught before anything is sent.

**A mat for each colour.** For a design cut from several materials, turn on **A mat
for each colour** in the Cut step: the colours are the materials to load, and each
goes on a mat of its own. Every mat is down the left; on the one shown, its pieces
are packed from the top-left corner of the material, a quarter inch apart. Holes and
details stay in their shape, grouped shapes of a colour stay together, and a line
drawn or a fold scored stays with what it's on, whatever its colour. Drag a piece to
move it about its mat, or onto another mat on the left (or onto **A mat of its
own**, at the bottom while you drag). It stays where you put it, and the layout
saves with the design; **Lay the mats out again** starts afresh. Choose **Cut mat
1** and load the mat when asked. When a mat is done the app says which is next and
what to load on it ("Load mat 2 of 3 with the red card stock"), and ticks off each
mat cut. A design that prints, or is cut in tiles, is cut as it's laid out.

**Attach** shapes (the link on the bar under the selection, with **A mat for each
colour** on) to keep them where they are. Attached shapes are cut on one mat
together, the colour of the topmost, exactly where they are on the canvas and to
each other, and the other pieces are arranged around them. They can go onto another
mat, but not move about it. **Detach** lets them be arranged again.

**From the roll** (**Roll** under Mat) there's no mat: feed the material in square
against the guide. A dashed line shows how much of the roll the cut uses, and the Cut
panel says how long that is. At the end the cutter feeds the material out to just
below the cut, to be cut off the roll there. With **A roll for each colour** on, it's
as with mats: a roll for each colour, its pieces packed from the top to use as little
of it as can be. A design that prints is cut from the printed page on a mat.

**Materials.** Choose what the design is cut from under **Material** in the Cut
panel: copy paper, card stock (light, 65–80 lb and heavy), textured, glitter, foil
and laminated card stock, photo paper, vellum, kraft board, chipboard (Kraft blade), thin
cardboard, adhesive, iron-on and printable vinyl, sticker paper, washi sheets,
bonded fabric, or cotton fabric and felt (rotary blade). It fills in the blade settings, says which
blade to put in which holder, and the design keeps it. The settings are starting
points to try on a spare piece first; changes you make under Blade are kept with the
material. Add your own materials with **+**: each takes the blade settings as they
are, and can be named, changed and forgotten. When a design has several mats, each
mat can have a material of its own: choose it with that mat shown.

**Weeding**, in the Cut step, is for vinyl and the like. **Weeding box** cuts a box
round the design, as far out as the margin, to lift it from the rest of the sheet.
**Weeding lines** cut the waste inside into strips that peel off easily: from the box
to the design, between its pieces, and across the waste, no further apart than you
set. They stop just short of every outline, so they never cut into the design, and
leave the insides of letters and holes alone. Weeding is cut after the design, shown
on the mat with it, and saved with the design, so `cut` on the command line cuts it
too.

**Layering.** For layered vinyl, a colour cut at a time and the layers stacked, turn on
**Marks to line up the layers** under Layering in the Cut step, with **A mat for each
colour** on. Each colour is then cut where it is in the design, the design moved into
the corner of the material as a whole, and the same small marks are cut on every mat
(or roll), outside the design at three of its corners: squares or crosses, as big and
as far out as you set. Three rather than four, so a layer can't go on the wrong way
round. Pieces can go onto another mat, but not move about it. Weed each layer, leaving
its marks. Lift the top layer with transfer tape and lay it on the next one down, still
on its backing, with the marks matched; press it down, lift the two together onto the
next, and so on, and peel the marks off at the end. The mats show the marks, a weeding
box takes them in, and `cut DESIGN.mcdesign --mat N` cuts them with each mat. A design
cut in tiles is cut as it's laid out, so there are no marks for layers: the tiles are
lined up by marks of their own.

A design cut in tiles is cut a tile at a time: the Cut step shows the tile to cut
next, outlined, with what it cuts, and arrows to choose another. Put that tile's
material in the mat's corner and choose **Cut tile 1**; when it's done, unload, load
the material for the next tile and cut that. Tiles with nothing on them are left out.

**Print, then cut.** Select a shape and turn on **Print, then cut out** in the
inspector: it prints in its colour, and the cutter cuts round it where it printed,
for stickers, labels and printed card stock. The material has to be a sheet the
printer takes, Letter, A4 or Legal (set under Mat, or with the buttons in the Print
step). The design then has a **Print** step showing the page as it will print: the
black registration marks in three corners, and shaded, the space round them and the
edge of the page the cutter can't reach once it has found the marks, with a dashed
line round the part it can. Shapes that print over that space are pointed out before
anything is printed. The marks' size and place, the printer, its paper type and the
print quality are in the panel on the right. **Print the design**, or **Save PDF** to
print it from somewhere else at 100% (actual size). When the ink is dry, put the page
in the top-left corner of the mat and choose **Cut the design** in the Cut step: the
cutter finds the marks first, then cuts every outline where it printed, with the same
calibration the cards use. Shapes that don't print are cut too, so a printed sticker
can have a plain cut line beside it.

**Bleed.** Each printed shape prints a little past the line it's cut along, so a cut
a little off leaves no white edge, as with the cards. It's 1 mm unless you change it
under **Bleed** in the Print step (0 for none, 3 mm at most), and the Print step shows
it. A colour or a pattern carries on past the outline; a picture or a flattened piece
has its edge carried out. Printed text isn't cut round, so it has none. Where two
pieces are closer than twice the bleed, each takes the half of the gap nearer it, so
neither prints on the other. On a sticker sheet the cut goes round each sticker's
border, so the border prints past it instead (a white border prints nothing on white
paper). The bleed never prints outside the registration marks or in the space round
them, and the cuts don't move.

**Several pages.** When the printed pieces don't fit one page, give the design
another: **Add one** by **Pages** under Mat, or in the Print step. The pages sit side
by side on the canvas, each a sheet on a mat of its own, and a shape is on the page
the middle of it is over, so you move a piece to another page by dragging it across,
or by choosing its **Page** in the inspector (**A new page** adds one). Dividers,
counters and printed QR codes or barcodes from the templates that don't fit one page
fill page after page and are added all at once. A page with nothing on it is left out,
and **Take one away** removes an empty last page. Every page prints in one go, one
print job or one PDF, each page with its own registration marks and only its own
pieces. The Cut step then cuts a page at a time: it shows the page to cut next, with
arrows to choose another, and a list of the pages that ticks each one off when it's
cut. Put printed page 1 on the mat and choose **Cut page 1**; when it's done, unload,
put the next printed page on the mat the same way and cut that. Nesting fits each
page's shapes on their own page. If a page comes out spoiled, print it again on its
own: under **Print again** in the Print step, choose the page and **Print page N**.
Only that page prints, with its marks, and it becomes the page the Cut step cuts next.
On the command line, `cut DESIGN.mcdesign --page N` cuts page N, and `pdf` or `print`
with `--page N` makes just that page.

**Flatten** (in the inspector, under Print) makes the selected shapes one piece, for
a picture built from several shapes, text on a badge, or a line drawn across a shape:
they print as they are, and the cutter cuts only the outline round them all (and any
hole right through), not each shape's own. The piece moves, sizes and turns as one.
**Unflatten** takes it apart into the shapes it was made of, where the piece now is.

**Pattern fills.** A printed shape can print with a pattern over its colour: choose
stripes, dots, checks, plaid, zigzags or glitter under **Fill** in the inspector, then
the pattern's colour, how far it goes before it repeats, and its angle. **Picture**
repeats a picture of your own (PNG, JPEG, WebP and the like) instead, at the size
you set; the design keeps where the picture is, so leave it there. The canvas shows
the pattern as it will print, and it turns with the shape.

**Mirroring.** Iron-on vinyl is cut from the back, shiny side down on the mat, so its
cut has to be the other way round: turn on **Mirror, for iron-on** in the Cut step,
and the mat shows the cuts mirrored across the material. A design with words in it,
or with shirt, tee, tote, hoodie, HTV or iron-on in its name, gets a reminder while
it's off. Sublimation and transfer paper are pressed on face down, so turn on
**Mirror, for sublimation or transfer paper** in the Print step: the page prints
mirrored, the registration marks stay where the cutter looks for them, and the cut
follows the print. The command line uses the design's settings.

**Sticker sheets.** For sticker paper, turn on **Make it a sticker sheet** in the
Print step. Each printed shape gets a border round it (3 mm unless you change it, in
white or a colour you choose), printed under it, and the cutter kiss-cuts round the
border: through the sticker but not its backing, so it peels off the sheet. The kiss
cut has its own depth, force, speed and passes, lighter than the cut right through,
under **Kiss cut** in the Cut step. They're kept with the material, as the blade
settings are, so choose **Sticker paper** (or your own material) under Material: it
starts from sticker paper's own settings, and what you change is there for the next
sheet. Try them first with **Test kiss cut**, under Kiss cut (or `magiccraft
test-cut --kiss`): it kiss-cuts a 25 mm square 10 mm in from the top-left corner of a
spare piece, with nothing printed. Peel the square off: it should come away cleanly,
and the backing under it should be whole. Under **Cut**, choose to leave the sheet
whole, to cut the sheet out round the stickers afterwards (the cutter finds the marks
again and cuts with the Cut step's blade settings, a margin out from the stickers), or
to cut each sticker right out instead. To make many of one sticker, select it and choose
**Fill the page**: copies go in rows, the gap you set apart, filling the page inside
the marks and clear of them. The Cut step's mat shows every cut in order, the sheet
last. Overlapping stickers each get their own border; flatten them first to make
one sticker of them.

**Folds** are scored before anything is cut, because pieces cut free can shift on
the mat: one light pass of the blade, enough to crease card without cutting it, or
a scoring stylus (see Tool holders below). Its force and AutoBlade depth (or the
stylus's force and speed) are under **Folds** in the Cut step, and are kept with the
material, as its blade settings are: light card stock can be scored more gently than
heavy. Every material starts from the same ones; try a fold on a spare piece first.
Each step is set up and sent on its own, one after the other, without unloading the
mat.

**Drawing.** Shapes set to **Draw with a pen** are drawn first, before anything is
scored or cut, so nothing has shifted and the pen doesn't skip over a crease. Put a
Silhouette sketch pen (or a pen in an adapter) in the tool holder the blade isn't
in: holder 2 when the blade is in 1. The pen has its own force and speed, under
**Pen** in the Cut step, the same whatever the material (they're the pen's, and it
draws on top), and is set up without the blade's offset or sharpened
corners. Every drawn shape is drawn with the one pen, whatever its colour; for more
colours, hide the rest and draw a colour at a time. The lines filling a shape are
drawn before the outlines, back and forth, one running on into the next along the
outline wherever that's short, so the pen lifts as little as it can; the Heat Pen
fills with foil the same way.

**Tool holders.** The blade goes in one holder (holder 1, unless you choose 2 under
Blade) and a pen or a scoring stylus in the other, chosen under **Tool holders** in
the Cut step. The job uses both in one go, in the right order: whatever is in the
other holder does its part first (the pen draws, or the stylus scores the folds,
each with its own force and speed), then the blade cuts. With the pen in, folds are
scored with the blade; with the stylus in, shapes can't be drawn, and the Cut step
says so. The Cut step tells you what to put in each holder ("Put the pen in tool
holder 2 and the blade in tool holder 1."), and so does the app when it starts and
`cut` on the command line. The Cameo has no command to swap tools in the middle of
a job, so each tool's part is sent as a job of its own, back to back without
unloading the mat, as inkscape-silhouette's Multiple Actions does. A cutter with one
tool holder (the Portraits) can't swap the pen for the blade by itself, so a job
that needs both is stopped before it starts: do each tool's shapes on their own,
hiding the rest.

**Other tools.** Instead of the blade, the blade's holder can have the **Kraft
blade** (for chipboard and other thick materials), the **rotary blade** (for fabric)
or the **punch tool** (for rhinestone templates); and instead of the pen, the other
holder can have the **Heat Pen**, which draws like a pen to press foil on. Each has
its own force and speed in the Cut step, starting points to try on a spare piece,
and is set up its own way: the Kraft blade allows for the blade offset (under
Advanced) and has its depth set on the blade itself; the rotary blade, which the
cutter turns to face the way it cuts, has no offset; the punch tool and the Heat
Pen are set up as a pen is. Only the AutoBlade has its depth set by the cutter.
MagicCraft can't set the Heat Pen's temperature, as there's no known command for
it: set it as the pen's instructions say, and let it heat up first. The Cut step
says so before you start. The Heat Pen's force and speed are the same whatever the
material, as the pen's are: what takes the foil is the heat, set on the pen.

Before anything moves, MagicCraft asks the cutter what's in each holder. When it
finds a tool it knows where another is needed (the AutoBlade where the pen should
be, which would cut instead of draw), the job stops and says what to swap. An
empty holder, or a tool it can't name (a pen in an adapter, the punch tool, the
Heat Pen), isn't questioned.

## Keyboard and screen readers

**The keyboard.** Everything can be done without a mouse. Tab and Shift+Tab go
through the buttons, fields and lists in order: the tabs and steps along the top, a
design's rail, the sheet or the mat, the panel on the right, then the status bar. A
ring shows which has the focus, and the panel scrolls to it; Enter or Space presses
it. Escape closes any dialog and the command palette (Ctrl+K), where every command
can be found by name. The keys work wherever the focus is, except while you type in
a field or a dialog is open. **Keyboard shortcuts** (F1, Ctrl+/ or Shift+?, or the
button on Home) lists every key, as the table below does.

- Alt+1, Alt+2 and Alt+3 go to the Cards (or Design), Print and Cut steps, and
  Alt+Home goes Home. Ctrl+Page Down and Ctrl+Page Up, or Ctrl+Tab and
  Ctrl+Shift+Tab, go to the next and previous tab.
- With the sheet of cards focused, the arrow keys choose the cards on it: left and
  right through the sheet, up and down a row. Delete removes the chosen card, and
  Page Up and Page Down go to the previous and next sheet.
- With a design's mat focused, the arrow keys nudge the selection (further with
  Shift) and Escape lets it go. While a design is showing, V, P and F choose the
  select, pen and freehand tools, and S turns symmetry on or off; 1 to 6 add a
  square, circle, triangle, star, heart and line, and T adds text. Ctrl+I imports a drawing or picture, and Ctrl+Shift+E
  exports the design.

**Text size.** Ctrl+Alt+Plus and Ctrl+Alt+Minus make the text, and everything with
it, larger and smaller, and Ctrl+Alt+0 puts it back to its usual size; so do
Ctrl+Plus, Ctrl+Minus and Ctrl+0, except where a design's mat is showing, which they
zoom instead. The size is also under Settings › Appearance, and it's kept for next
time. With large text in a small window, the search field at the top narrows and
then makes way (Ctrl+K still opens the palette), and a design's rail scrolls.

**Screen readers.** Turn on Orca (Super+Alt+S in GNOME) and it reads MagicCraft:
each button, field, list row and tick box by its name, including the buttons that
only show an icon, and each field with the label beside it. The sheet of cards says
which sheet it is, how many cards are on it and which is selected; a design's mat says
how many shapes it has and which are selected.

**Contrast.** In every appearance (Light, Warm, Dim, Dark and High contrast) the
app's text stands out from what's behind it by at least 4.5 to 1, and the focus ring
by at least 3 to 1, as WCAG AA asks.

### Every key

| Keys | What they do |
| --- | --- |
| **Moving around** | |
| `Tab`, `Shift+Tab` | Go to the next or previous button, field or list |
| `Enter`, `Space` | Press the button that has the focus |
| `Esc` | Close a dialog or the command palette |
| `Ctrl+K` | Search the commands by name |
| `Shift+?`, `F1`, `Ctrl+/` | Keyboard shortcuts |
| `Alt+Home` | Home |
| `Ctrl+Page Down`, `Ctrl+Tab` | The next tab |
| `Ctrl+Page Up`, `Ctrl+Shift+Tab` | The tab before |
| `Alt+1` | The Cards step, or a design's Design step |
| `Alt+2` | The Print step |
| `Alt+3` | The Cut step |
| `Ctrl+,` | Settings |
| `Ctrl+Q` | Quit |
| **Text size** | |
| `Ctrl+Alt+Plus`, `Ctrl+Alt+=` | Larger text |
| `Ctrl+Alt+Minus` | Smaller text |
| `Ctrl+Alt+0` | Text at its usual size |
| `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` | The same, except on a design's mat, which they zoom |
| **Files** | |
| `Ctrl+N` | New project |
| `Ctrl+Shift+N` | New design |
| `Ctrl+O` | Open project |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save as |
| `Ctrl+Shift+E` | Save sheets as PDF, or export a design |
| `Ctrl+W` | Close project |
| **Editing** | |
| `Ctrl+Z` | Undo |
| `Ctrl+Shift+Z` | Redo |
| `Ctrl+A` | Select all |
| `Delete` | Delete the selection |
| **Cards** | |
| `Ctrl+F` | Search Scryfall |
| Arrow keys | With the sheet focused: choose the card to the left or right, or in the row above or below |
| `Page Up`, `Page Down` | Previous and next sheet |
| `Ctrl+P` | Print sheets |
| `Ctrl+Enter` | In Add cards: find the cards in the list |
| **Designs** | |
| `V` | Select tool |
| `P` | Pen tool |
| `F` | Freehand tool |
| `S` | Symmetry on or off: what you draw repeats round a centre |
| `1`, `2`, `3`, `4`, `5`, `6` | Add a square, circle, triangle, star, heart or line |
| `T` | Add text |
| `Ctrl+I` | Import a drawing or picture |
| `Ctrl+D` | Duplicate |
| `Ctrl+G` | Group |
| `Ctrl+Shift+G` | Ungroup |
| `Ctrl+]` | Bring forward |
| `Ctrl+[` | Send backward |
| `Ctrl+C`, `Ctrl+X`, `Ctrl+V` | Copy, cut and paste shapes, into another design too |
| Arrow keys | With the mat focused: nudge the selection 1 mm (1/16 in) |
| `Shift` and the arrow keys | Nudge it 10 mm (1/4 in) |
| `Esc` | Let go of the selection |
| `Ctrl+Plus`, `Ctrl+=` | Zoom in on the mat |
| `Ctrl+Minus` | Zoom out |
| `Ctrl+0` | Fit the mat in the window |
| **Drawing and editing points** | |
| `Enter` | Finish the pen's line |
| `Backspace` | Take back the pen's last point, or take out the selected points |
| Arrow keys | Nudge the selected points |
| `Esc` | Let go of the line being drawn, then of the pen; or stop editing points |

## Command line

The app's jobs can also run from a terminal. They share the app's blade, printer and
calibration settings.

```text
magiccraft [PROJECT.mtgproxy ...]   Open the app, with these projects
magiccraft devices                  List cutters, on USB and Bluetooth, and printers, with
                                    each printer's paper types, ink levels and problems
magiccraft import LIST|LINK OUT.mtgproxy [--skip-basics] [--skip-owned]
                  [--prefer oldest|newest] [--regular-frame]
                                    Look up a deck list or CSV card list file, or a
                                    deck link, and save a project. A Cube Cobra
                                    profile link lists its cubes' links.
                                    --skip-owned leaves out cards you own;
                                    --prefer and --regular-frame choose the
                                    printing of cards the list leaves open
magiccraft update PROJECT [--new OUT.mtgproxy] [--check]
                                    Look at the deck a project was imported from
                                    again, list the cards added and cut, and bring
                                    the project up to date. --new saves the new
                                    cards as a project of their own; --check only
                                    lists the changes
magiccraft make-card PROJECT --name NAME [--cost COST] [--type TYPE]
                  [--text TEXT] [--flavor TEXT] [--pt P/T] [--art IMAGE] [--copies N]
                                    Draw a playtest card and add it to the project
                                    (made if it doesn't exist); \n in TEXT starts a
                                    new paragraph
magiccraft low-ink PROJECT OUT.mtgproxy
                                    Save a copy with each card as its text, black
                                    on white, to playtest for a fraction of the ink
magiccraft collection [FILE] [--forget]
                                    Import your collection (a CSV export or a
                                    card list), show it, or forget it
magiccraft add-tokens PROJECT       Add the tokens and emblems the cards make
magiccraft offline [SET|CUBE_LINK|PROJECT] [--no-tokens] [--remove NAME]
                                    Download a set (by its code, like mh3), a Cube
                                    Cobra cube or a project's cards, with their images
                                    and the tokens they make, to add and print them
                                    with no internet. Again, it brings the download up
                                    to date. Without one, list what's downloaded;
                                    --remove takes one away
magiccraft export-list PROJECT [OUT] [--format printings|names|cubecobra|csv]
                                    Write the cards as a list for a deck site, or
                                    print it when there's no OUT
magiccraft pdf PROJECT OUT.pdf [--fronts] [--sheets N|N-M]
                                    Write the print sheets, each followed by its
                                    back when card backs are on
magiccraft pdf DESIGN.mcdesign OUT.pdf [--page N]
                                    Write a design's printed shapes on a page the
                                    size of its material, with registration marks:
                                    every page of one printed on several, or page N
magiccraft print PROJECT [--backs] [--sheets N|N-M]
                                    Print the fronts at 100%, or with --backs the
                                    backs, after turning the printed sheets over.
                                    --sheets 9-15 prints sheets 9 to 15 only
magiccraft print DESIGN.mcdesign [--page N]
                                    Print a design's printed shapes, to cut out
                                    after: every page in one go, or page N (pages
                                    count from 1)
magiccraft export DESIGN.mcdesign OUT.svg|.dxf|.pdf|.png [--dpi N]
                                    Export a design for other programs, as the
                                    extension says: an SVG of its shapes in their
                                    colours, a DXF of its outlines with a layer for
                                    each colour, a PDF page or a PNG picture the
                                    size of its material. --dpi sets the PNG's
                                    pixels to the inch (300 unless it says)
magiccraft color-test PROJECT OUT.pdf [--card N]
                                    Write a colour test sheet of card N
magiccraft papers [NAME] [--type [TYPE]]
                                    List your papers, or put the one named in the
                                    printer. --type lists the printer's own paper
                                    types; --type TYPE sets one for the paper in
                                    the printer (default for the printer's default)
magiccraft color-chart PROJECT OUT.pdf|--print [--cards 1,3,5]
                                    Make a colour chart for the paper in the
                                    printer, with proxies of cards you own
magiccraft calibrate-lamp [BLANK_SCAN] [--device NAME] [--dry-run]
                                    Calibrate the scanner's lamp for the paper in
                                    the printer from a blank sheet of it
magiccraft scan OUT.png [--device NAME]
                                    Scan the glass at 300 dpi and 16 bits per
                                    colour where the driver allows, with the
                                    scanner's automatic adjustments off
magiccraft measure-color CHART_SCAN [CARDS_SCAN] [--dry-run] [--even-any]
                                    Measure the paper's colour from the scans and
                                    save it for the paper. --even-any evens out
                                    the lamp's light however uneven it is
magiccraft cut PROJECT --sheet N [--dry-run] [--pause] [--svg OUT.svg]
                  [--material NAME]
                                    Cut one printed sheet (sheets count from
                                    1). --pause waits after the marks are read,
                                    to peel off a sticky note
magiccraft cut DESIGN.mcdesign [--tile N] [--dry-run] [--pause] [--svg OUT.svg]
                  [--material NAME]
                                    Cut a design, from the mat's top-left corner
                                    (or the roll's), or where it printed when it
                                    has printed shapes; one cut in tiles a tile
                                    at a time (the first with something on it,
                                    unless --tile says). It says first what goes
                                    in each tool holder. --pause waits after the
                                    marks are read, when the design printed
magiccraft cut DESIGN.mcdesign --page N [--dry-run] [--pause] [--svg OUT.svg]
                  [--material NAME]
                                    Cut one printed page of a design printed over
                                    several, where it printed (pages count from
                                    1; without --page, page 1)
magiccraft cut DESIGN.mcdesign --mat N [--dry-run] [--svg OUT.svg]
                  [--material NAME]
                                    Cut one mat of a design cut on a mat for
                                    each colour, laid out as the Cut step shows
                                    them (mats count from 1, and so do rolls
                                    when it's cut from the roll)
magiccraft cut DRAWING.svg|.dxf|.pdf|.ai|.eps [--page N] [--dry-run]
                  [--svg OUT.svg] [--material NAME]
                                    Cut a drawing's outlines: an SVG, PDF,
                                    Illustrator or EPS file where its page puts
                                    them (in the middle when they're off the
                                    mat), a DXF in the middle of the mat.
                                    --page chooses a PDF's page (from 1; without
                                    it, page 1). EPS files, and text that isn't
                                    outlined, are read through Ghostscript
magiccraft texture PROJECT --sheet N [--look gold|foil|off] [--foil FOIL]
                  [--cut-foil] [--test-press] [--dry-run] [--pause] [--svg OUT.svg]
                                    Press textured foil's grooves with the
                                    stylus, then cut without moving the mat.
                                    --look and --foil set the project's texture
                                    and save it. Foil card under a sticker is
                                    pressed from the mat's corner, and
                                    --cut-foil cuts its cards out.
                                    --test-press presses a 30 mm square of the
                                    sheet's first card into a spare piece
magiccraft foils                    List the foils, how each goes on, and the
                                    stylus and material each is pressed and
                                    cut with
magiccraft test-cut [--card mtg|poker|japanese] [--dry-run] [--material NAME]
                  [--kiss]          Cut one card outline on blank paper, to try
                                    the cutter and blade before printing.
                                    --kiss kiss-cuts a 25 mm square instead,
                                    with the material's kiss cut
magiccraft materials                List the materials and how each is cut. A cut
                                    takes its design's material, or the paper's
                                    for cards, unless --material names another
magiccraft calibration-pdf OUT.pdf [--paper letter|a4|legal] [--project PROJECT]
magiccraft cut-calibration [--paper letter|a4|legal] [--project PROJECT]
                  [--dry-run]
magiccraft calibrate [--paper letter|a4|legal] [--project PROJECT]
                  X,Y X,Y X,Y X,Y X,Y
                                    Enter the readings at targets 1 to 5.
                                    --project lays the sheet out on that
                                    project's page, marks and all
magiccraft calibrate --reset        Forget the calibration
magiccraft back-test-pdf OUT.pdf [--paper letter|a4|legal]
                                    The back alignment test: print page 1, turn
                                    the sheet over as for card backs, print page 2
magiccraft align-backs X,Y X,Y X,Y X,Y
                                    Enter where the crosses landed on grids 1 to 4
                                    to set the nudge
magiccraft upgrade [--check] [--yes]
                                    Look for a new version, show what's new, and
                                    when you say yes, download and install it
```

`--svg` writes the cut paths over the marks, so you can check a job by eye before
cutting. The command line doesn't tick sheets off in the project; the app does.

## Files

| What | Where |
| --- | --- |
| Projects | `*.mtgproxy` (JSON). Images beside the project are stored as relative paths |
| Designs | `*.mcdesign` (JSON, a project with a design in it, pictures kept inside it) |
| Drawings and pictures to import into designs | `*.svg`, `*.dxf` (ASCII), `*.pdf`, `*.ai`, `*.eps`, `*.png`, `*.jpg` |
| 3D models to unfold into papercraft | `*.obj`, `*.stl` (text or binary) |
| Settings | `~/.config/magiccraft/settings.json` |
| Your collection | `~/.local/share/magiccraft/collection.json` |
| Scryfall images and prepared print images | `~/.cache/magiccraft/` (safe to delete) |
| Sets, cubes and cards downloaded for offline use | `~/.local/share/magiccraft/offline/` (kept when you delete the cache) |
| Scans made in the app | `~/.local/share/magiccraft/scans/` |
| Playtest card images | `~/.local/share/magiccraft/playtest/` |
| Copies of projects with unsaved changes | `~/.local/share/magiccraft/recovery/` |
| The cut history | `~/.local/share/magiccraft/history.json` (the newest 1000 cuts and prints) |
| What's done in the hardware checklist | `~/.local/share/magiccraft/hardware-checklist.json` |

While a project has unsaved changes, the app keeps a copy of it every few seconds. If
the app or the computer stops without closing properly, the next start opens those
projects again as they were, still unsaved. Saving a project, closing it, or quitting
normally drops its copy.

Every file is saved whole or not at all: the app writes a new file beside the old one
and only then puts it in its place, so a crash or a power cut while saving leaves the
old file as it was.

Each file says which version of its format it's in. A file saved by an older version
of MagicCraft opens as it always did, and the first time you save over it, the file as
it was is kept beside it, as `Deck.format-1-backup.mtgproxy` for `Deck.mtgproxy`, so
that version can still open it. A project or design saved by a newer version doesn't
open: the app tells you to update MagicCraft to open it. Settings saved by a newer
version can't be read, so the app starts from its defaults, tells you so, and keeps
the newer ones beside its own when it saves them. Projects and designs saved by this
version don't open in 0.2.0 or older.

[docs/file-format.md](docs/file-format.md) describes each of these files field by
field: what each field means, its units and default, the versions of the format, and
how a file from an older version is brought up to date.

Files from before the app was renamed, under `mtg-proxy-printer`, are moved over the
first time it runs, and projects that point at the old folders still find their
images.

## Troubleshooting

**"No cutter found."** Check that the Cameo is switched on, and either plugged in by
USB, or paired in your system's Bluetooth settings with Bluetooth on. Then run
`magiccraft devices`.

**"No permission to use the cutter on USB."** Install the udev rule (see Install), then
unplug the cutter and plug it back in.

**Bluetooth.**

- *"Bluetooth is off."* Turn it on in your system's Bluetooth settings.
- *"The cutter … isn't paired with this computer."* It's been seen nearby, but isn't
  paired. Pair it in your system's Bluetooth settings, then choose **Look again**
  under Cut › Cutter. MagicCraft doesn't pair cutters itself.
- *"Couldn't reach the cutter … over Bluetooth."* Switch it on and bring it within a
  few metres. A phone or tablet connected to it (Silhouette's own app, say) keeps it
  from answering: disconnect that first.
- *"The cutter … no longer accepts this computer's pairing."* It's forgotten the
  pairing, after a reset or being paired somewhere else. Remove it in your system's
  Bluetooth settings and pair it again.
- *"The Bluetooth connection to the cutter … dropped."* Unload the mat and check it
  before you cut again: the cut stopped where the connection did. Keep the cutter
  close for long jobs.
- Your system's Bluetooth settings show the cutter as disconnected while a cut runs,
  and may list none of its services when it's connected there. That's as it should
  be: MagicCraft talks to the cutter itself, and gives it back when the cut ends.
- The Flatpak needs to use Bluetooth and talk to the system's Bluetooth service
  (BlueZ). It may unless you've taken that away, in Flatseal for example.

**"The cutter is busy."** Another program has the cutter open, for example Silhouette
Studio in a virtual machine, or a CUPS queue that was created automatically for it.
Close that program, or delete the queue in your printer settings.

**The cutter can't find the registration marks.**

- Make sure the sheet sits square in the top-left corner of the mat.
- Check that the marks printed dark black and nothing covers them (tape, a glossy
  coating, strong light from a window).
- Try a thicker mark line or a larger inset under **Print › Registration marks**.
- A card's black border, dark art or foil close to a mark can look like the mark to
  the cutter's sensor, above all on the card next to the bottom-left mark. Cover
  that card (or whatever a design prints there) with a sticky note while the marks
  are read. Turn on **Wait after reading the marks** under Cut › Cutter, for a sheet
  of cards or a design that printed (or add `--pause` on the command line): once
  the marks are found, the cutter goes back to the start, with the bottom of the
  sheet out in front, and waits while you peel the note off. Choose **Continue** to
  cut. A clear space of 5 mm or more around the marks keeps cards out of the way
  too, but fits fewer cards on a sheet.

**Cuts are consistently off in one direction.** Run the calibration (above). If the
error grows across the sheet by more than a few tenths of a millimetre, the printer
is probably scaling: check the print dialog and the driver's settings for any "fit"
or "borderless expansion" option. Calibration corrects up to 2% of stretch; more
than that is refused, because it's a setting to fix rather than an error to measure.

**"No scanner found."** Run `scanimage -L`. If it lists nothing, install a driver
for the scanner (see Install) and check that it's switched on and connected. The app
looks again when you choose the refresh button in the Measure dialog.

**The measurement says the paper read at the top of the scale.** The scanner is
brightening its scans. Scan from the app, or turn off the automatic adjustments in
the software you scan with.

**A deck link doesn't work.** Check that the deck is public or unlisted. If the site
turned the app away, use the site's export to copy the list as text and paste that.

**Cuts wander or the card stock slips.** Use a mat that's still sticky, turn on
**Track enhancing** under Cut › Advanced, and slow the speed down.

## Building and testing

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

GitHub Actions runs these on every push to main and every pull request, and checks that the app
still builds with the oldest Rust it supports (`rust-version` in `Cargo.toml`).

To see how long the app takes with a big cube (540 cards), a collection (1,000 cards) and a
design of 2,000 shapes, run the speed check. It times opening and saving them, drawing each
view, moving shapes, the PDF, the cuts and undo, counts the card thumbnails kept in memory
once the list has been scrolled through, and prints a table. It makes up its own card
images, the size of Scryfall's, without the network, and keeps them in `MTGPP_SPEED_DIR` for
the next run. Point `XDG_CACHE_HOME` somewhere of its own too, so it leaves your image cache
alone, and `XDG_CONFIG_HOME` at an empty folder, so it times the app as it starts out rather
than with your settings (it reads settings but never saves them):

```sh
B=/tmp/magiccraft-speed; mkdir -p $B/config
XDG_CONFIG_HOME=$B/config XDG_CACHE_HOME=$B/cache MTGPP_SPEED_DIR=$B/files \
  cargo test --release --lib speed -- --ignored --nocapture
```

`MTGPP_SPEED_ONLY=cards` or `MTGPP_SPEED_ONLY=design` times just those. Each time is the
middle of several runs, with the longest after it; run it twice and compare, as a busy
machine slows some runs. To see where the time goes, a profiler can run the test binary that
`cargo test --release` names, with the same arguments after it.

To make a release: set the version in `Cargo.toml`, put the date in that version's
heading in `CHANGELOG.md`, commit, and push a tag such as `v0.1.0`, or publish a
release for a new tag on GitHub's website (leave its notes empty to get the
changelog's). The Release workflow tests the app, builds the `.deb` and the tarball (`packaging/bundle.sh`,
which you can run yourself with [cargo-deb](https://github.com/kornelski/cargo-deb)
installed), installs both to try them, and publishes them with the changelog's
section as the release notes. Before it publishes, `packaging/sign.sh` signs each
download with the release key from the repository's `MINISIGN_SECRET_KEY` and
`MINISIGN_PASSWORD` secrets and checks each signature with
`packaging/magiccraft-release.pub`; without the secrets, or with a key that doesn't
match, nothing is published. Run the workflow by hand to build the downloads without
publishing.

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
- Deck site formats were worked out with the help of
  [mtg_parser](https://github.com/lheyberger/mtg-parser)'s recorded responses. No
  code was copied from it.
- Design system: [craft-ui](https://github.com/treeforjs/craftworks).
- Fonts: [Inter](https://rsms.me/inter/) and
  [JetBrains Mono](https://www.jetbrains.com/lp/mono/), SIL Open Font License.
- Single-line fonts: the Hershey Fonts, as distributed in
  [hershey-fonts](https://github.com/kamalmostafa/hershey-fonts). The Hershey Fonts
  were originally created by Dr. A. V. Hershey while working at the U. S. National
  Bureau of Standards. The format of the Font data in this distribution was
  originally created by James Hurt, Cognition, Inc., 900 Technology Park Drive,
  Billerica, MA 01821 (mit-eddie!ci-dandelion!hurt). The acknowledgement and use
  restriction that come with the data are in `assets/fonts/hershey/hershey.txt`.
- Icons: [Lucide](https://lucide.dev), ISC License.

## Disclaimer

Proxies are for casual and playtest games, not for sale or for sanctioned play. This
project isn't affiliated with or endorsed by Wizards of the Coast, Silhouette
America, Epson, Scryfall or any of the deck sites it reads. Magic: The Gathering is
a trademark of Wizards of the Coast LLC. Please follow
[Scryfall's API guidelines](https://scryfall.com/docs/api); the app limits its
request rate and caches images to keep the load light.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT License](LICENSE-MIT), at your option. The bundled fonts and icons keep their
own licenses (see `assets/`).
