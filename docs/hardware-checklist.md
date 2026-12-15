# Hardware checklist: the first runs on a Cameo 5 and an ET-2980

MagicCraft has only been run against a simulated cutter. This is the list to go through
on the real machines: a Silhouette Cameo 5 (set up Tuesday to Thursday, December 15–17)
and an Epson ET-2980 printer and scanner (from Friday, December 18). What the runs turn
up becomes the [0.4.0 release](../ROADMAP.md): fixes, default blade and stylus settings
from real cuts and presses, and troubleshooting written from what actually goes wrong.

Print it, and fill it in by hand as you go.

- Each step says what to do, what passing looks like, what to write down, and where a
  failure points: the setting to change, or the part of the app that would need fixing.
- Buttons and fields are in **bold**, named as the app shows them. *Cut › Blade* is the
  Blade section of the panel on the right in the Cut step. Names in *italics* are
  commands in the palette (Ctrl+K). `magiccraft …` is the command line, which shares
  the app's settings.
- *Cut › Material* is what you're cutting, chosen in the Cut step. In a design, the
  **Material** row under **Mat** is something else: the size of the sheet on the mat.
- *(optional)* marks a step for a tool or material you may not have. Skip it and say so.
- The steps are in an order that uses little material and few tool changes: the
  AutoBlade stays in tool holder 1 throughout, and holder 2 changes as few times as it
  can. A test cut needs only a quarter of a Letter sheet (about 108 × 140 mm) in the
  mat's top-left corner.

**Run log**

| Date | Steps done | App version (`magiccraft --version`) | Notes |
| --- | --- | --- | --- |
| | | | |
| | | | |
| | | | |
| | | | |

## Before you start

### Install what needs sudo

MagicCraft is installed in `~/.local` with `install.sh --no-udev`. These need your
password, so do them at the desk.

- [ ] **The cutter's udev rule**, so the app can use the cutter without root. From this
      repository (a release tarball has the same `70-silhouette-cameo.rules` at its top):

      ```sh
      sudo cp packaging/70-silhouette-cameo.rules /etc/udev/rules.d/
      sudo udevadm control --reload && sudo udevadm trigger
      ```

      Then unplug the cutter and plug it back in.
- [ ] **CUPS**, to print: `sudo pacman -S cups`, and start it with
      `sudo systemctl enable --now cups.service`. The printer is added in 2.1.
- [ ] **SANE and Epson Scan 2**, to scan: `sudo pacman -S sane`, and Epson's Linux
      driver, Epson Scan 2 (`epsonscan2`, with its network plugin to scan over Wi-Fi).
      SANE's own Epson driver doesn't list the ET-2980. The scanner is tried in 2.9.

### Materials and tools

Letter size throughout, as the app's sheets are unless you change them.

**Paper and card**

- [ ] Copy paper, 20 lb (75 gsm): about 30 sheets. Test cuts, the first calibration
      sheet, and trying designs before they go on anything dearer.
- [ ] Matte card stock, 65–80 lb (175–215 gsm), the stock you'll print cards on: about
      25 sheets.
- [ ] Inkjet sticker paper, matte white: 4 sheets.
- [ ] Adhesive vinyl in three colours, a 12 × 12 in sheet of each, and transfer tape.
- [ ] Iron-on (heat-transfer) vinyl: a piece about 6 × 6 in.
- [ ] *(optional)* Heavy card stock, 100–110 lb: the jigsaw and the deck box.
- [ ] *(optional)* A scrap each of light card stock (50–65 lb), textured, glitter and foil
      card stock, photo paper, vellum, kraft board, printable vinyl, washi sheet and
      bonded fabric, to try their blade settings.
- [ ] *(optional)* Chipboard (1 mm) or thin cardboard, for the Kraft blade; felt, for the
      rotary blade; rhinestone template material and a few stones.
- [ ] *(optional)* Clear inkjet sticker paper: 2 sheets, for the foils under a clear
      sticker.

**Foils.** The ten in `src/texture.rs`. Each is optional; one laminate is enough to try
the press.

| Foil | How it goes on | Have it? |
| --- | --- | --- |
| Holographic laminate | Over the print | |
| Sparkle laminate | Over the print | |
| Shattered glass laminate | Over the print | |
| Gold laminate | Over the print | |
| Clear gloss laminate | Over the print | |
| Metallic card stock (inkjet) | Printed on | |
| Holographic sticker paper (inkjet) | Printed on, then stuck onto card stock | |
| Gold mirror card | Under a clear sticker | |
| Silver mirror card | Under a clear sticker | |
| Holographic card | Under a clear sticker | |

**Mats, blades and tools**

- [ ] A 12 × 12 in cutting mat that's still sticky, and a spare.
- [ ] The AutoBlade, in tool holder 1.
- [ ] Silhouette sketch pens, or a pen in an adapter, for tool holder 2.
- [ ] A scoring stylus, an embossing tool or an empty pen, for tool holder 2: needed for
      textured foil, optional for folds.
- [ ] *(optional)* A 12 × 24 in mat, and a strong-grip mat for felt and fabric.
- [ ] *(optional)* The ratchet blade, Kraft blade, rotary blade, punch tool, and the Heat
      Pen with its foil.
- [ ] A steel rule in millimetres (calipers reading 0.1 mm are better), a magnifier, a
      pin, a bright light or a window, sticky notes, scissors, a weeding hook, and a
      scraper or brayer to smooth laminate.
- [ ] A phone that reads QR codes and barcodes.
- [ ] A few real Magic cards you own, not foil, with plenty of colour between them, and
      one to lay cut cards on. *(optional)* Sleeves, for the deck box.
- [ ] *(optional)* An iron or heat press, for the iron-on.

### Recording results

- [ ] Keep a copy of the settings and the starting values before anything changes:

      ```sh
      mkdir -p ~/hardware-runs
      cp ~/.config/magiccraft/settings.json ~/hardware-runs/settings-before.json
      magiccraft materials > ~/hardware-runs/materials-before.txt
      magiccraft foils > ~/hardware-runs/foils-before.txt
      ```

      Copy `settings.json` again at the end of each phase (`settings-phase1.json`, and so
      on), so you can see what changed.
- Write down every number a step's table asks for: the settings you tried, the ones you
  kept, the measurements, and anything the app said word for word when it went wrong.
- Photograph each result next to a rule, and keep the pieces in an envelope marked with
  the step number.
- Save the `--svg` files a step writes in `~/hardware-runs`.

What the app learns is kept here (the Flatpak keeps the same under
`~/.var/app/io.github.treeforjs.MagicCraft/`):

| What | Set in | Saved in |
| --- | --- | --- |
| A material's blade, holder, depth, force, speed and passes | Cut › Material, Cut › Blade | `settings.json`, `materials` (only those changed from how they come, and your own) |
| The blade settings in use, blade offset, overcut, track enhancing, mat | Cut › Blade, Cut › Advanced | `settings.json`, `cut` |
| The calibration | Cut › Calibration | `settings.json`, `cut.offset_x_mm`, `cut.offset_y_mm`, `cut.stretch` |
| Folds, pen, scoring stylus, Heat Pen, Kraft, rotary and punch force and speed; what's in each holder | a design's Cut step: Folds, Pen, Tool holders | `settings.json`, `cut.tools` |
| Each foil's stylus force, speed and passes | Cut › Textured foil | `settings.json`, `foil_stylus` (only foils changed from how they start); its holder in `stylus` |
| Wait after reading the marks | Cut › Cutter | `settings.json`, `pause_after_marks` |
| Each paper: paper type, Cut as, colour, measurement, lamp calibration, price | Print › Printer, Print › Colour | `settings.json`, `print.paper` (the one in the printer) and `print.papers` |
| The backs' nudge, and how the paper is turned | Print › Card backs | `settings.json`, `print.backs` |
| The Home checklist's ticks | Home | `settings.json`, `setup` |
| Bleed, gap and registration marks for cards; the printer margin | Print › Sheet, Print › Registration marks | the project (`.mtgproxy`) |
| The texture's look, pattern, detail, area and margin | Cut › Textured foil | the project (`.mtgproxy`) |
| Kiss cut, sticker border, bleed, material, weeding, layer marks of a design | a design's Print and Cut steps | the design (`.mcdesign`) |
| Scans made in the app | Measure… | `~/.local/share/magiccraft/scans/` |

### The test project and the trial design

Made once, used all the way through. Save both in `~/hardware-runs`.

- [ ] **`hardware-test.mtgproxy`**: **New project** (Ctrl+N), then **Add cards** with
      one sheet's worth of cards (the Print step says how many fit a sheet). Put in:
      the real cards you own (for the colour and the size), a few with black borders and
      dark art (the hardest for the cutter's sensor beside a mark), a double-faced card
      (for the backs), and a gold-framed card (for **Gleaming gold**).
- [ ] **`foil-trial.mtgproxy`**: a project with just one card, from the list above. Each
      foil is tried on that one card, so a try takes one card's worth of foil.
- [ ] **`blade-trials.mcdesign`**: **New design** (Ctrl+Shift+N), and under **Mat**:
      **Mat** **12 × 12 in**, **Material** **Letter**. Materials are tried from its Cut
      step: in a card project, choosing a material also changes the **Cut as** of the
      paper in the printer.

## Phase 1: the cutter alone (December 15–17)

Nothing here needs the printer. The AutoBlade is in holder 1 from 1.1 to 1.12, and the
design features in Phase 4 marked *no printer* can be done after 1.12, before the pen goes
in.

### 1.1 Connect the cutter

- [ ] Switch the Cameo on and connect it by USB (not only Bluetooth).
- [ ] `lsusb | grep -i 0b4d` shows the cutter as `0b4d:____`. The app knows the Cameo 5
      as `0b4d:1140`.
- [ ] `magiccraft devices` lists it under *Cutters:* as *Cameo 5 (USB bus … device …)*.
- [ ] Open the app. Home's **Getting set up** ticks *Connect the cutter* ("Found the
      Cameo 5."), and the status bar says *Cameo 5 connected*.

**If not:**

- *"No cutter found."* and `lsusb` shows another number after `0b4d:`: the app doesn't
  know that model number. It goes in `MODELS` in `src/cutter/gpgl.rs`.
- *"No permission to use the cutter."*: the udev rule isn't in, or the cutter wasn't
  plugged in again after it.
- *"The cutter is in use by another program."*: a CUPS queue made for it by itself, or
  another program. Delete the queue in the printer settings. The app takes the cutter
  from the kernel's printer driver itself (`src/cutter/usb.rs`).

Notes: ______________________________________________________________

### 1.2 Dry runs

Two kinds: the app's **Dry run**, with nothing sent to the cutter, and an air run on the
Cameo with no blade in, where everything moves but nothing is cut.

- [ ] Open `blade-trials.mcdesign`, go to the Cut step, tick **Dry run** under
      *Cut › Cutter*, and choose **Test cut**. The status bar says *Dry run, no cutter*,
      and the run ends with *Test cut done*.
- [ ] In `hardware-test.mtgproxy`'s Cut step, still on **Dry run**, choose **Cut sheet 1**
      in the top bar. It goes through to the end with no error. Click the sheet's **Cut**
      box under **Sheets** to untick it again.
- [ ] `magiccraft test-cut --dry-run` says what it would cut and how many bytes it would
      send.
- [ ] `magiccraft cut ~/hardware-runs/hardware-test.mtgproxy --sheet 1 --dry-run --svg
      ~/hardware-runs/sheet1.svg`, and open the SVG: the cuts lie on the card edges,
      inside the marks.
- [ ] Untick **Dry run**.
- [ ] *(optional)* Air run: take the AutoBlade out of holder 1, put a sheet of copy paper
      in the mat's corner, and run `magiccraft test-cut`. The head should move round a
      card shape without touching anything. If the cutter complains or won't start with
      no tool in, note it and don't use air runs later.

**Passes if:** every run finishes, and the messages say what to load where.

**If not:** a dry run that fails is a fault in the app, not the cutter: note the message.

Note: a dry run in the app counts as done (see the gaps at the end). After these, Home
already ticks *Try a test cut*: the real one is 1.3.

Notes: ______________________________________________________________

### 1.3 Test cut on copy paper

- [ ] In `blade-trials.mcdesign`'s Cut step, choose **Copy paper (20 lb, 75 gsm)** under
      *Cut › Material*. *Cut › Blade* shows depth 2, force 10, speed 8, 1 pass.
- [ ] Put a quarter sheet of copy paper in the mat's top-left corner, square against the
      grid.
- [ ] Choose **Test cut** under *Cut › Cutter* (or
      `magiccraft test-cut --material copy-paper`). When the app asks, load the mat with
      the button on the Cameo.
- [ ] *Cut › Cutter* now says the firmware and what's in each holder. Write it down.

**Passes if:** the card drops out cleanly all round, the outline closes where it started,
the corners are round, the 63 mm side runs across the mat and the 88 mm side down it,
and the mat is barely marked. Laid on a real card, it matches.

| Measure | Should be | Measured |
| --- | --- | --- |
| Width (across the mat) | 63.0 mm | |
| Height (down the mat) | 88.0 mm | |
| From the paper's left edge | 10.0 mm | |
| From the paper's top edge | 10.0 mm | |
| Corners match a real card's | yes | |

Firmware: ________ Tools reported: ______________________________

**If not:**

- Width and height both off by the same factor: the cutter's units, `UNITS_PER_MM` in
  `src/cutter/gpgl.rs`.
- The two sides swapped: the axes in `path_commands` in `src/cutter/gpgl.rs`.
- Right size but squarish or bulging corners, or a tab where it started: *Cut › Advanced*,
  **Blade offset** (0.9 mm) and **Overcut** (1 mm).
- Not 10 mm from the edges: where the cutter starts on the mat. The calibration doesn't
  apply to cuts without marks, and there's no setting for this (see the gaps).
- *"The cutter didn't answer while …"*: note what it was doing; `magiccraft test-cut`
  shows the same messages in the terminal.

### 1.4 Size and place over the whole mat

The test cut checks a small card. This checks the cutter's scale and squareness over a
whole sheet, and the order of the cuts.

- [ ] In `blade-trials.mcdesign`, add a square from the rail. Unlock the size (the lock
      beside **Size**) and set **Position** 10, 10 mm and **Size** 190 × 250 mm. Add a
      circle 30 mm across inside it.
- [ ] *Cut › Material* **Copy paper (20 lb, 75 gsm)**, a whole Letter sheet in the mat's
      corner, and **Cut the design** in the top bar.
- [ ] Watch the order: the circle inside is cut before the square round it.

**Passes if:**

| Measure | Should be | Measured |
| --- | --- | --- |
| Left edge to the cut | 10.0 mm | |
| Top edge to the cut | 10.0 mm | |
| Width | 190.0 mm | |
| Height | 250.0 mm | |
| Diagonal, top left to bottom right | 314.0 mm | |
| Diagonal, top right to bottom left | 314.0 mm | |

**If not:** a size off by the same share both ways is the cutter's units (as in 1.3); one
way only, the feed (try **Track enhancing** under *Cut › Advanced*); diagonals that
differ, the paper went in at an angle or slipped. A hole cut after its outline:
`src/design/cut.rs`, which orders the cuts.

### 1.5 Blade settings for card stock

The default card stock settings in the next release come from this step.

- [ ] In `blade-trials.mcdesign`'s Cut step, choose **Card stock (65–80 lb)**: depth 7,
      force 30, speed 10, 2 passes (the README's starting point).
- [ ] A quarter sheet of the card stock you print on, in the mat's corner. **Test cut**.
- [ ] Change one setting at a time under *Cut › Blade* until it cuts cleanly. What you set
      is kept with the material ("Changed from its starting settings.").
- [ ] Once it cuts cleanly, try it with 1 pass, and with speed 5, and keep the fastest
      that's still clean.

**Passes if:** the card drops out without tearing or fluffing at the corners, both passes
run in one groove, and the mat is lightly scored, not cut deep.

| Try | Depth | Force | Speed | Passes | Through all round? | Mat |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 7 | 30 | 10 | 2 | | |
| 2 | | | | | | |
| 3 | | | | | | |
| 4 | | | | | | |
| 5 | | | | | | |
| Kept | | | | | | |

Card stock (brand and weight): ______________________________

**If not:** still attached in places: a little more depth or force, or another pass.
Scored deep into the mat: less. Torn corners: slower, or a new blade. The settings go
into `BUILT_IN` in `src/materials.rs` after the runs.

### 1.6 Other materials, with the AutoBlade

Same as 1.5, a quarter sheet or a scrap each, starting from the material's own settings.
Only the ones you have. Laminated card stock is card stock with any laminate smoothed
over it, film side up.

| Material | Starts at D / F / S / P | Kept D / F / S / P | Clean? |
| --- | --- | --- | --- |
| Card stock, light (50–65 lb) | 5 / 22 / 8 / 1 | | |
| Card stock, heavy (100–110 lb) | 9 / 33 / 5 / 2 | | |
| Textured card stock | 8 / 32 / 6 / 2 | | |
| Glitter card stock | 10 / 33 / 3 / 2 | | |
| Foil card stock | 6 / 24 / 5 / 2 | | |
| Card stock, laminated | 8 / 33 / 5 / 2 | | |
| Photo paper | 4 / 20 / 5 / 1 | | |
| Vellum | 2 / 12 / 5 / 1 | | |
| Kraft board | 9 / 33 / 5 / 2 | | |
| Washi sheet | 1 / 6 / 5 / 1 | | |
| Fabric, bonded | 3 / 20 / 3 / 1 | | |

D / F / S / P is depth, force, speed and passes. `magiccraft test-cut --material NAME`
cuts with a material's settings (as you've changed them) without choosing it in the app.

### 1.7 Kiss cuts, and iron-on

A kiss cut goes through the top layer and leaves the backing whole.

- [ ] **Adhesive vinyl** (1 / 8 / 8 / 1): a scrap of vinyl in the corner, **Test cut**.
- [ ] **Sticker paper** (3 / 14 / 8 / 1): a quarter sheet of blank sticker paper,
      **Test cut**. Printed sticker sheets have kiss settings of their own (3.8), which
      start at force 10, speed 5, depth 2, 1 pass: write both down.
- [ ] *(optional)* **Printable vinyl** (2 / 10 / 8 / 1).

**Passes if:** the card shape weeds out cleanly, and bent over, the backing shows no cut
from behind.

| Material | Kept D / F / S / P | Backing whole? | Weeds cleanly? |
| --- | --- | --- | --- |
| Adhesive vinyl | | | |
| Sticker paper | | | |
| Printable vinyl | | | |

Then iron-on, mirrored, with weeding:

- [ ] **New design**, **Add text** with the T on the rail: *HTV 123* in a bold font,
      about 30 mm high. *Cut › Material* **Iron-on (heat-transfer) vinyl**
      (1 / 6 / 8 / 1).
- [ ] In the Cut step, turn on **Mirror, for iron-on**, and under **Weeding** turn on
      **Weeding box** and **Weeding lines**.
- [ ] The iron-on shiny side down in the mat's corner, and **Cut the design**.

**Passes if:** seen through the shiny carrier, the words read the right way round; the
carrier isn't cut; the box comes off round the words; the lines stop short of every
letter, the waste peels away in strips, and the insides of the letters stay. *(optional)*
Pressed onto fabric, it reads the right way.

Iron-on kept D / F / S / P: ______ Weeding **Margin** ______ **Lines apart** ______

**If not:** the carrier cut through: less depth or force. Lines cutting into letters:
`src/design/weed.rs`.

### 1.8 Folds and perforations

- [ ] **New design**. A rectangle 100 × 60 mm (**Action** **Cut**), and three lines across
      it from the rail: one with **Action** **Score a fold**, one **Perforate** with
      **Perforated**, one **Perforate** with **Dashed**.
- [ ] *Cut › Material* **Card stock (65–80 lb)**. Under *Tool holders*, **Holder 1**
      **Blade**, **Holder 2** **Pen**: with **Pen** there, the folds are scored with one
      light pass of the blade. Under **Folds**: **Force** 10, **Depth** 1.
- [ ] A quarter sheet of card stock, and **Cut the design**.

**Passes if:** the fold is scored first, then the cuts; the card bends cleanly along the
fold without splitting; the perforation tears along its line and holds while handled;
the dashes are even and the lines start and end with a cut.

| Folds | Force | Depth | Folds cleanly? | Cuts through? |
| --- | --- | --- | --- | --- |
| Start | 10 | 1 | | |
| Try | | | | |
| Kept | | | | |

Perforated tears well? ____ Dashed looks even? ____

**If not:** the fold cuts through: less force or depth under **Folds**. Doesn't crease:
more, or the scoring stylus (1.15).

### 1.9 A mat for each colour, and attached shapes

- [ ] **New design**. A circle and a star (each new shape comes in a colour of its own),
      and a small square given the circle's **Colour** in the inspector, well away from
      the circle on the canvas.
- [ ] In the Cut step, turn on **A mat for each colour**. The mats are down the left.
      With each mat shown, choose *Cut › Material* **Copy paper (20 lb, 75 gsm)**: it's
      kept for that mat.
- [ ] **Cut mat 1** with a quarter sheet of copy paper. When it's done, the app says what
      to load on mat 2. Load it and cut that.
- [ ] Back in the Design step, select the circle and the small square, and attach them
      (the link button on the bar under the selection, or *Attach: cut where they are on
      the mat*). **Cut mat 1** again, on a sheet big enough to reach both.

**Passes if:** each mat's pieces are cut where its preview shows them, packed from the
corner; the app names the mat to load next; once attached, the circle and the square are
cut exactly where they are on the canvas, measured from the mat's corner.

**If not:** pieces in the wrong place on a mat: `src/design/mats.rs`.

### 1.10 Tiles

- [ ] **New design**. Under **Mat**, set the material's size to 100 × 130 mm (it fits a
      quarter Letter sheet). Add a circle 180 mm across.
- [ ] Turn on **Cut in tiles**, **Overlap** 10 mm, **Join** **Marks**. It says how many
      tiles.
- [ ] In the Cut step, **Cut tile 1** with copy paper in the corner, then each next tile.

**Passes if:** laid one over another with the numbered crosses matched, the tiles make a
smooth circle, with no step at a seam over 0.5 mm.

Biggest step at a seam: ______ mm. *(optional)* With **Join** **Tabs**, the glue tabs
line up: ______

**If not:** `src/design/tile.rs`.

### 1.11 From the roll *(optional)*

Needs vinyl or paper on a roll.

- [ ] **New design**. Under **Mat**, choose **Roll**, and set the material's length to
      about 400 mm. A few shapes along it. *Cut › Material* **Adhesive vinyl**.
- [ ] **Cut the design**, and load the roll with no mat, square against the guide.

**Passes if:** the cuts are where the canvas shows them, from the roll's top-left corner,
and at the end the cutter feeds the vinyl out to just below the cut. The Cut step says
how much of the roll it uses: ______ (said) ______ (measured).

**If not:** the material wanders: **Track enhancing** under *Cut › Advanced*. Doesn't
feed out: `feed_out_commands` in `src/cutter/gpgl.rs`.

### 1.12 The 12 × 24 in mat *(optional)*

- [ ] In `blade-trials.mcdesign`, under **Mat**: **Mat** **12 × 24 in**, **Material**
      **12 × 24 in**, and a 50 mm square with **Position** 10, 540 mm. Copy paper under
      it.

**Passes if:** the cutter takes the long mat and cuts the square 540 mm down: ______ mm.

Now is a good time for the Phase 4 steps marked *no printer* (4.1 to 4.7), while only the
blade is in.

### 1.13 The pen, in tool holder 2

Tool change: put a sketch pen in holder 2. The AutoBlade stays in 1.

- [ ] **New design**:
  - **Add text**, font **Hershey Sans** (or Hershey Script), *Hello 123*, about 15 mm,
    **Action** **Draw with a pen**.
  - A circle 40 mm across, **Draw with a pen**, with **Fill with pen lines** (spacing
    0.6 mm, **Outline** on).
  - A 50 mm square, **Draw with a pen**, and a 54 mm square, **Cut**. Select both and
    choose *Centre across* and *Centre down*, so the cut is 2 mm outside the drawn line
    all round.
- [ ] *Cut › Material* **Copy paper (20 lb, 75 gsm)** or **Card stock (65–80 lb)**, as
      you load. Under *Tool holders*, **Holder 1** **Blade**, **Holder 2** **Pen**; under
      **Pen**, **Force** 18, **Speed** 10. The Cut step says *Put the pen in tool holder 2
      and the blade in tool holder 1.*
- [ ] A half sheet of copy paper or card stock, **Cut the design**.
- [ ] *Cut › Cutter* now says what's in each holder: ______________________

**Passes if:** the pen draws everything first, then the blade cuts, in one go without
unloading. The letters are whole, with no gaps where the pen
lifted; the fill shades evenly without tearing; the drawn square is 2 mm inside the cut
on every side.

| Gap, drawn line to cut | Left | Right | Top | Bottom |
| --- | --- | --- | --- | --- |
| Should be | 2.0 | 2.0 | 2.0 | 2.0 |
| Measured | | | | |

Pen force / speed kept: ______ / ______

**If not:** skipping lines: more pen force, or slower. Blobs at corners: faster. Gaps that
differ by side: the two holders don't line up with each other, and nothing in the app
moves one to match the other (see the gaps); the place would be the tool setup in
`src/cutter/gpgl.rs`.

### 1.14 Both holders in one job, and the wrong-tool check

- [ ] **New design**. *Templates…* (the package button on the rail): **Folded card**, at
      a size that fits half a Letter sheet, **Add the folded card**. **Add text** on its
      front in Hershey Sans, **Draw with a pen**.
- [ ] *Cut › Material* **Card stock (65–80 lb)**, half a sheet, **Cut the design**.

**Passes if:** it draws, scores the fold, then cuts, one stage after another without
unloading (the progress counts the stages: *(1 of 3)* and so on), and the words sit
where the canvas shows them on the folded front.

Then the check that the cutter won't start with the wrong tool in:

- [ ] Under *Cut › Material* choose **None** (so no material's settings change), and set
      *Cut › Blade* **Tool holder** to **2**. The Cut step now says *Put the pen in tool
      holder 1 and the blade in tool holder 2.* Leave the AutoBlade in holder 1 and the
      pen in 2, and choose **Cut the design**.
- [ ] Set **Tool holder** back to **1**, and *Cut › Material* back to **Card stock
      (65–80 lb)**.

**Passes if:** the job stops before anything moves, saying *Tool holder 1 has the
AutoBlade in it, where the job needs the pen.*

**If not:** if it starts, choose **Stop cutting** at once. The cutter doesn't report its
tools the way the app expects: `is_wrong` and the tool codes in `src/cutter/tools.rs`.

### 1.15 The scoring stylus, and foil under a clear sticker

Tool change: take the pen out of holder 2 and put the stylus in. It stays there for the
textured foil in 3.11.

- [ ] After the next cut, *Cut › Cutter* says what the cutter reports in holder 2 with
      the stylus in: ______________________
- [ ] Open the design from 1.8. Under *Tool holders*, **Holder 2** **Scoring stylus**;
      **Folds** now says the folds are scored with the stylus, at **Force** 20 and
      **Speed** 5. A quarter sheet of card stock, **Cut the design**.

**Passes if:** a crease deeper and cleaner than the blade's in 1.8, with nothing torn.

Stylus folds kept, force / speed: ______ / ______

Foil under a clear sticker is pressed and cut from the mat's corner, with no marks, so the
foil cards can be made now and the clear stickers printed in 3.11. *(optional: needs gold
or silver mirror card, or holographic card)*

- [ ] Open `foil-trial.mtgproxy`, Cut step, **Textured foil**: tick **Press a texture into
      foil**, choose **Gold mirror card** under **Foil**, and **Textured foil** (or
      **Gleaming gold** for a gold-framed card). The **Stylus** shows holder 2, force 16,
      speed 5, 1 pass.
- [ ] Put the mirror card in the mat's top-left corner, against the guide, and choose
      **Press the texture**. The app asks for a piece the size of the paper; with one
      card on the sheet, a piece reaching from the corner well past where the card is on
      the preview will do. Write down how long the section said it would take, and how
      long it took.
- [ ] Without moving the mat, **Cut the foil cards** (cut as **Foil card stock**).
- [ ] The same for **Silver mirror card** and **Holographic card**, each on its own piece.

| Foil | Start F / S / P | Kept F / S / P | Said / took (min) | Grooves crisp, not torn? | Cut clean? |
| --- | --- | --- | --- | --- | --- |
| Gold mirror card | 16 / 5 / 1 | | | | |
| Silver mirror card | 16 / 5 / 1 | | | | |
| Holographic card | 14 / 5 / 1 | | | | |

**If not:** the foil tears or cracks: less stylus force. Grooves faint: more force, or 2
passes. What you set is kept for that foil; the arrow beside **Stylus** takes it back.
Grooves that sit off the card's outline: the corner origin, as in 1.3, or the holders, as
in 1.13.

### 1.16 The Heat Pen *(optional)*

- [ ] In the design from 1.13, under *Tool holders* choose **Heat Pen** for holder 2, and
      put it in. Set its temperature as its instructions say and let it heat up: the app
      can't set it, and the Cut step says so.
- [ ] The Heat Pen's foil over card stock. **Heat Pen** **Force** 10, **Speed** 3. Hide
      the 54 mm cut square (its eye in the list of shapes), and **Cut the design**.

**Passes if:** the foil goes down along the lines and fills the circle, with nothing
scorched. Kept force / speed / temperature: ______ / ______ / ______

### 1.17 Kraft blade, rotary blade, punch tool *(optional)*

Use a small design here rather than **Test cut**: a test cut always asks for the blade,
so with the Kraft or rotary blade in, the tool check may stop it (see the gaps).

- [ ] **Chipboard (1 mm)**: a design with a 50 mm square and *Cut › Material*
      **Chipboard (1 mm)**, which says *Put the Kraft blade in holder 2, set to depth 6 by
      hand.* Tape the chipboard to the mat. **Cut the design**.
- [ ] **Felt**: *Cut › Material* **Felt**, the rotary blade in holder 2, a strong-grip
      mat.
- [ ] **Punch tool**: a rhinestone template (4.6), with **Punch tool** for **Holder 1**
      under *Tool holders*, and the punch tool in holder 1 in place of the AutoBlade.

| Tool, material | Kept D / F / S / P | Through? | Notes |
| --- | --- | --- | --- |
| Kraft blade, chipboard | | | |
| Rotary blade, felt | | | |
| Punch tool, template material | | | |

### End of Phase 1

- [ ] Put the AutoBlade in holder 1 and the stylus in holder 2.
- [ ] `cp ~/.config/magiccraft/settings.json ~/hardware-runs/settings-phase1.json`
- [ ] Home's **Getting set up**: *Connect the cutter* and *Try a test cut* ticked.

## Phase 2: the printer (from December 18)

### 2.1 Set up the printer

- [ ] Add the ET-2980 in the system's printer settings: a driverless (IPP Everywhere)
      queue, or one with Epson's own driver (ESC/P-R). *(optional)* Add both and run 2.2
      to 2.6 on each: Epson's driver names its paper types with the quality in them but
      doesn't report ink, while a driverless queue reports ink and the paper loaded.
- [ ] `magiccraft devices` lists it under *Printers:* with its model, *Ink: …*,
      *Quality: …*, *Prints to within … mm of the paper's edge*, and its paper types.
- [ ] Home ticks *Set up the printer* ("Cards print on …").

Queue name and driver: ______________________________

**If not:** *"Printers: none set up in CUPS"*: CUPS isn't running, or the queue isn't
added. *"CUPS has this printer as black and white only"*: remove the queue and add it
again.

### 2.2 Papers and paper types

- [ ] `magiccraft papers --type` lists the paper types the printer offers.
- [ ] In `hardware-test.mtgproxy`'s Print step, under *Print › Printer*, add a paper for
      each stock with **+**, with its **Name**, **Paper type** and **Cut as**:

| Paper (Name) | Paper type | Cut as |
| --- | --- | --- |
| Copy paper | | Copy paper (20 lb, 75 gsm) |
| Card stock | | Card stock (65–80 lb) |
| Card stock, laminated (the same stock, for laminate foils) | | Card stock, laminated |
| Sticker paper | | Sticker paper |
| *(optional)* Heavy card stock | | Card stock, heavy (100–110 lb) |
| *(optional)* Metallic card stock | | Card stock (65–80 lb) |
| *(optional)* Holographic sticker paper | | Card stock, laminated |
| *(optional)* Clear sticker paper | | Sticker paper |

A separate paper for laminated sheets keeps **Cut as Card stock, laminated** in the
Textured foil section from changing how plain card stock is cut (see the gaps).

**Passes if:** choosing a paper under **Paper** fills in *Cut › Blade* with that
material's settings, as tuned in Phase 1.

### 2.3 Printing at 100%

- [ ] In `hardware-test.mtgproxy`, choose the **Copy paper** paper under
      *Print › Printer*, load copy paper, and in the Cut step print the calibration sheet:
      *Cut › Calibration* › **Print**. Keep the sheet for 3.1.
- [ ] Measure the black registration marks: the square at the top left, and the corner
      brackets at the top right and bottom left. Each mark's outer edge should be the
      **Inset** (8 mm) from the paper's edge, and the marks span the paper less twice
      that.

| Measure (Letter) | Should be | Measured |
| --- | --- | --- |
| Long side, outer edge to outer edge | 263.4 mm | |
| Short side, outer edge to outer edge | 199.9 mm | |
| Mark to the nearest edge, each of the four sides | 8.0 mm | |

On A4 the spans are 281.0 and 194.0 mm.

**Passes if:** the spans are within 0.3 mm. The edges may differ by a millimetre or so
(that's the printer's shift, which calibration corrects), but each mark is printed
whole, solid black.

**If not:** spans too small or too big: something is scaling the page. Look for "fit to
page" or borderless expansion in the driver's settings (`lpoptions -p QUEUE -l`). The app
sends `print-scaling=none` (`src/printing.rs`). Calibration refuses more than 2% of
stretch.

### 2.4 Margins

- [ ] Hover over **Printer margin** under *Print › Registration marks*: it says what the
      printer reports. The printer says ______ mm; the sheets allow ______ mm (3 mm to
      start with).
- [ ] If the Printer section warns that the sheets leave less room than the printer
      needs, choose **Use … mm**, and print the calibration sheet again.

**Passes if:** no warning, or none after **Use**, and every mark prints whole, including
the bottom ones (printers often need more room at the bottom).

**If not:** a mark cut off at an edge: raise the **Inset**, and note the real margin.
The default margin and inset are in `LayoutSettings::default` in `src/layout.rs`.

### 2.5 Ink levels and printer problems

- [ ] The Printer section shows each ink's level as a bar, or says they aren't reported
      (a driverless queue reports them once something has printed; Epson's driver
      doesn't).
- [ ] Compare them with the tanks: Black ____ Cyan ____ Magenta ____ Yellow ____
- [ ] Take the paper out and print a calibration sheet: the Printer section (choose the
      refresh button by **Printer**) and `magiccraft devices` say *The printer is out of
      paper.* Put the paper back and let the job finish.
- [ ] Later, when the printer itself warns of low ink: the app says *Low ink: …* and
      `magiccraft devices` marks it *(low)*. Date seen: ______

**If not:** levels or problems missing, or wrong: `inks` and `alerts` in
`src/printing.rs`, from what CUPS reports.

### 2.6 The loaded-paper check

Only a driverless queue says what's loaded. `magiccraft devices` shows *Paper loaded: …*.

- [ ] With Letter in the tray, set *Print › Sheet* › **Paper** to A4. The Printer section
      says *The printer says it has Letter paper loaded, and the sheets are A4. Load A4,
      or change the paper under Sheet.*
- [ ] Set **Paper** back to Letter: the warning goes.

**If not:** no *Paper loaded* line at all: the printer doesn't say, and the check can't
work for it (note it). A line, but no warning: `loaded_problem` in `src/printing.rs`.

### 2.7 Paper types on card stock, and the colour test

- [ ] Choose **Card stock**, and print sheet 1 of `hardware-test.mtgproxy` (**Print 1
      sheet** in the top bar, Ctrl+P) with two or three paper types, a sheet each.
      Mark each sheet with its type. With Epson's driver, **Quality** is set by the paper
      type.
- [ ] Pick the best by eye, next to the real cards, and keep that type for the paper.
- [ ] Select a card with plenty of colour and choose **Colour test** under
      *Print › Colour*. Card 2 is how cards print now. Enter the numbers of the one
      closest to the real card.

| Paper type | Dry after (min) | Colour | Sharpness | Notes |
| --- | --- | --- | --- | --- |
| | | | | |
| | | | | |
| | | | | |

Kept: type ______________ Brightness ____ Contrast ____ Saturation ____

**If not:** printing stops with a message that the printer doesn't offer the type: choose
one it lists.

### 2.8 Lining up the backs

- [ ] In `hardware-test.mtgproxy`, turn on **Print card backs** under
      *Print › Card backs* (the **Back alignment** section shows once backs print).
- [ ] Card stock in the tray. *Print › Back alignment* › **Front**.
- [ ] Turn the sheet over, put it back in the tray, set **Turn paper** to how you turned
      it, and choose **Back**.
- [ ] Against the light, or with a pin through each cross, read where each lands on the
      grid behind it: right and down are positive, the small squares are 0.5 mm. Enter the
      readings and choose **Apply readings**.
- [ ] Print the test again on a fresh sheet and read it: every reading close to 0.

How the sheet goes back in: ______________ **Turn paper**: ______________

| Round | Grid | Right, mm | Down, mm |
| --- | --- | --- | --- |
| 1 | 1 Top left | | |
| 1 | 2 Top right | | |
| 1 | 3 Bottom left | | |
| 1 | 4 Bottom right | | |
| 2 | 1 Top left | | |
| 2 | 2 Top right | | |
| 2 | 3 Bottom left | | |
| 2 | 4 Bottom right | | |

Nudge set: right ______ mm, down ______ mm. The app said the crosses agree to within
______ mm.

**If not:** a warning that the crosses disagree: the paper went in at an angle, or a
reading is wrong; check the sheet sits against the tray's guide. A test that reads worse
the second time: **Turn paper** is the wrong way. The fit is in `src/backalign.rs`.

### 2.9 Measuring the colour with the scanner

- [ ] `scanimage -L` lists the ET-2980's scanner: ______________________
- [ ] In `hardware-test.mtgproxy`, choose **Measure…** under *Print › Colour*, with the
      card stock paper chosen.
- [ ] **Calibrate the scanner's lamp**: a blank sheet of the card stock over the whole
      glass, lid closed, **Scan a blank sheet**. It says how much the light varied along
      the lamp: ______ %.
- [ ] **Print the colour chart**: tick the cards you own a real copy of, and
      **Print chart**. Let it dry.
- [ ] **Scan the chart**, printed side down, lid closed.
- [ ] **Scan your real cards**: cut out the reference card (the card of squares, first on
      the chart) with scissors for now, or with **Cut it out** after 3.2. Lay it on the
      glass with the real cards, a little apart, and **Scan the cards**.
- [ ] **Measure**, read the report, and choose **Use for Card stock**.
- [ ] Print sheet 1 again and compare with the real cards by eye.

| What the report says | |
| --- | --- |
| Lamp: light varied by | |
| Real cards compared | |
| Better or worse than the colour test's numbers? | |

**If not:** *"No scanner found."*: Epson Scan 2 isn't in, or the scanner is off; then
**Look for scanners again**. The report says the paper read at the top of the scale: the
scanner is brightening its scans. The scanning is in `src/scanner.rs`, the lamp in
`src/lamp.rs` and the measuring in `src/colorcal.rs`.

### End of Phase 2

- [ ] `cp ~/.config/magiccraft/settings.json ~/hardware-runs/settings-phase2.json`
- [ ] Home ticks *Set up the printer*, *Line up the backs* and *Check the colour*.

## Phase 3: print, then cut

The AutoBlade in holder 1 throughout; the stylus in holder 2 for 3.11. Card stock first,
then sticker paper, then foils, so the paper in the tray changes as little as it can.

A card sheet is cut as its paper's **Cut as** says. A design keeps a material of its
own: in each design's Cut step, choose *Cut › Material* before cutting (**Card stock
(65–80 lb)** unless the step says otherwise).

### 3.1 Reading the registration marks

- [ ] In `hardware-test.mtgproxy`, choose the **Copy paper** paper under
      *Print › Printer*, so it's cut as copy paper. Put the calibration sheet from 2.3 on
      the mat the way the Cut step's preview shows it, with the black square at the top
      left, square against the grid.
- [ ] *(optional)* An air run first, if 1.2 allowed it: the AutoBlade out, and
      `magiccraft cut-calibration`. The cutter should find all three marks and trace the
      slits in the air. Then put the blade back in, keeping the sheet on the mat.
- [ ] *Cut › Calibration* › **Cut**. The status bar says *Reading the registration
      marks*, then it cuts a short slit across each ruler of the five targets.

**Passes if:** it finds the marks the first time, and every slit crosses its ruler.

Found the marks after ______ s. Tries needed: ______

**If not:** *"The cutter couldn't find the registration marks"*:

- Check the sheet sits square in the corner, and that nothing shiny or a strong light is
  near the marks.
- Try a thicker line (**Thickness**, 0.5 mm to start with) or a bigger **Inset** under
  *Print › Registration marks*, print again, and note what worked.
- What the cutter is told about the marks, and where it searches (10 mm round them), is
  `registration_commands` in `src/cutter/gpgl.rs`; how they're drawn is in `src/pdf.rs`.

### 3.2 Calibration

- [ ] At each target, read where the vertical slit crosses the **X** ruler and the
      horizontal slit the **Y** ruler: right and down are positive, halfway between ticks
      is 0.25. Enter all ten under *Cut › Calibration* and choose **Apply readings**.
- [ ] Print and cut a second calibration sheet, this time on **Card stock**, and read it.
- [ ] If any reading is still over 0.25, enter them and apply again, on a third sheet.

| Target | Round 1 X | Round 1 Y | Round 2 X | Round 2 Y | Round 3 X | Round 3 Y |
| --- | --- | --- | --- | --- | --- | --- |
| 1 Top left | | | | | | |
| 2 Top right | | | | | | |
| 3 Middle | | | | | | |
| 4 Bottom left | | | | | | |
| 5 Bottom right | | | | | | |

After applying, the app said the targets agree to within ______ mm. **Across** ______
**Down** ______. Stretch noted: ______________________

**Passes if:** every reading on the last sheet is within 0.25 mm of 0, and the app says
the targets agree inside the bleed.

**If not:** a warning that the targets disagree by more than the bleed: a misread ruler,
or a sheet not flat and square on the mat. More than 2% of stretch is refused: the printer
is scaling (2.3). The fit is in `src/calibration.rs`.

### 3.3 A sheet of cards, fronts and backs

- [ ] Choose **Card stock**. In `hardware-test.mtgproxy`, **Print card backs** on, and
      print sheet 1's front (**Print 1 sheet**). Let it dry.
- [ ] When the app says to turn the paper over, turn it as in 2.8 and choose **Print
      backs** in that message.
- [ ] Note the card next to the bottom-left mark: ______________________
- [ ] Put the sheet on the mat as the preview shows, and **Cut sheet 1**.
- [ ] If the marks aren't found, or the card beside a mark is dark: print another sheet,
      cover that card with a sticky note, turn on **Wait after reading the marks** under
      *Cut › Cutter*, and cut. Once the marks are found the cutter goes back to the start
      and waits: peel the note off and choose **Continue**.

**Passes if:** the marks are found; every card is cut on its edges with no white sliver on
its front; each back's border is even all round; the corners match a real card; the
double-faced card's back face is behind its front; **Sheets** ticks Front, Back and Cut.
With the sticky note, the cut still lands on the edges after the wait.

| Card (slot) | White sliver on the front? Where? | Back border L / R / T / B (mm) |
| --- | --- | --- |
| 1 | | |
| 2 | | |
| 3 | | |
| 4 | | |
| 5 | | |
| 6 | | |
| 7 | | |
| 8 | | |
| 9 | | |

Marks found without the sticky note? ______ With it? ______

**If not:**

- Slivers on one side of every card: the calibration (3.2). On some cards only: the
  sheet moved on the mat, or the stretch. Raising **Bleed** under *Print › Sheet* (1 mm
  to start with) hides a small error, but doesn't fix one.
- Backs off by the same amount everywhere: the nudge (2.8). Off by different amounts: the
  paper goes in at an angle.
- The cut moves after the wait: the move back to the start after reading the marks
  (`run_stages_pausing` in `src/cutter/mod.rs`).

### 3.4 Several pages: counters

The first printed design, and a design printed over two pages.

- [ ] **New design**, *Templates…*, **Counters and tokens**: enough **+1/+1** and
      **Poison** counters, at **Size** 18 mm, that the button says **Add the counters and
      tokens, 2 pages**. Add them.
- [ ] Choose **Card stock**. In the Print step, **Print the design**: both pages print in
      one go.
- [ ] In the Cut step, put page 1 on the mat and **Cut page 1**; then page 2 and **Cut
      page 2**.

**Passes if:** each page's marks are found, every counter is cut round its edge with no
white rim (the bleed is 1 mm), and its words are inside it.

White rim on any counter? ______ Where? ______________________

**If not:** a page cut with the other page's shapes: `src/design/pages.rs`. Rims on one
side only: calibration, as for cards.

### 3.5 The printed deck box

- [ ] With `hardware-test.mtgproxy` open, *Make a deck box for this deck*. In the new
      design: the sleeves you use, **Print the front** on, the **Name**, a card for the
      **Art**, and **Add the deck box**.
- [ ] Heavy card stock if you have it (choose its paper), otherwise **Card stock**.
      **Print the design**, then **Cut the design** (or a page at a time, if it comes in
      two).
- [ ] Fold it, print outwards, and put the cards in.

**Passes if:** the folds are scored on the lines between the printed panels; the name and
art sit square on the front; the colour reaches past every cut; the cards go in with a
little room, sleeved or not.

Folds off the panel edges by ______ mm. The cards fit? ______

**If not:** folds that crack: *Folds* force or depth (the fold settings are shared by
every material; see the gaps). Too tight: `src/design/deck_box.rs`.

### 3.6 Card dividers

- [ ] With `hardware-test.mtgproxy` open, *Make card dividers for this deck*, then **By
      colour** for seven. **Add the card dividers**.
- [ ] Card stock, **Print the design**, **Cut the design** (or each page).

**Passes if:** each divider is cut round its face and tab, the label sits inside its tab,
and the colours reach the cut.

### 3.7 Jigsaw

- [ ] **New design**, import a photo (*Import a drawing or picture…*, or the import
      button on the rail), select it, and *Make a jigsaw of the picture…*: **Pieces** 4
      across, 3 down, then **Add the jigsaw puzzle**.
- [ ] Heavy card stock (or card stock), its paper chosen, and *Cut › Material* **Card
      stock, heavy (100–110 lb)** (or **Card stock (65–80 lb)**). **Print the design**,
      then **Cut the design**.

**Passes if:** the pieces come apart whole, the tabs don't tear, and the puzzle goes
together with the picture matching across every join.

### 3.8 A sticker sheet

- [ ] **New design**, **Material** **Letter** under **Mat**. Two or three shapes and a
      word, each with **Print, then cut out** on (under **Print** in the inspector).
- [ ] In the Print step, turn on **Make it a sticker sheet**: **Border** 3 mm, in a pale
      colour so you can see it, **Cut** **Kiss-cut**. Select one sticker and **Fill the
      page**.
- [ ] Set the kiss cut from 1.7's sticker paper results: **Kiss force**, **Kiss speed**,
      **Kiss depth**, **Kiss passes**.
- [ ] Choose the **Sticker paper** paper, **Print the design**, let it dry, **Cut the
      design**.
- [ ] A second sheet with **Cut** set to **Kiss-cut, cut the sheet out**. Cutting the
      sheet out goes through the backing with the Cut step's blade settings: start from
      *Cut › Material* **Card stock, light (50–65 lb)**, and note what works.

**Passes if:** every sticker peels off cleanly, the backing is whole (no cut showing from
behind), the border prints past each kiss cut, and the second sheet is then cut right out
round the stickers.

Cutting the sheet out, kept D / F / S / P: ______________

| Kiss | Force | Speed | Depth | Passes | Peels? | Backing whole? |
| --- | --- | --- | --- | --- | --- | --- |
| Start | 10 | 5 | 2 | 1 | | |
| Try | | | | | | |
| Kept | | | | | | |

**If not:** these settings are kept in this design only; type the kept ones into each new
sticker sheet (see the gaps). They start from `Kiss::default` in `src/design/sticker.rs`.

### 3.9 QR codes and a barcode

- [ ] **New design**, *Templates…*, **QR code**: a link of your own under **Says**,
      **Correction** **15%**, **Size** 40 mm, **Finish** **Print, then cut**, **How many**
      4. **Add the QR code**.
- [ ] Then **Barcode**: **Kind** **EAN-13**, 12 digits under **Says** (the app works out
      the check digit), **Words under the bars**.
- [ ] On sticker paper (or card stock): **Print the design**, **Cut the design**.
- [ ] Point the phone at each.

**Passes if:** the phone reads every QR code and the barcode at arm's length, and each is
cut round its clear border.

Smallest QR **Size** the phone still reads (try 25 and 15 mm, as far as the app allows):
______ mm.

### 3.10 The colour chart's reference card

Only if 2.9 used scissors.

- [ ] Print the colour chart again from **Measure…**, and with it on the mat choose
      **Cut it out**. The cutter finds the chart's marks and cuts the reference card out.

**Passes if:** the reference card is cut on its edges, with no squares cut into.

### 3.11 Textured foil, each foil

The stylus is in holder 2 (from 1.15) and the AutoBlade in holder 1. Each try uses
`foil-trial.mtgproxy`, one card on the sheet.

**Over the print: the five laminates.**

- [ ] Choose the **Card stock, laminated** paper (its **Cut as** is **Card stock,
      laminated**). Print sheet 1 of `foil-trial.mtgproxy` and let it dry.
- [ ] *Cut › Textured foil*: **Press a texture into foil**, the laminate under **Foil**,
      and **Textured foil** (or **Gleaming gold** on a gold-framed card).
- [ ] Smooth the laminate over the card, trimmed to keep it off the marks.
- [ ] **Press the texture**. Then, without moving the mat, **Cut sheet 1**.

To save card stock, the four coloured laminates start alike (force 10, speed 5, 1 pass):
a sheet of `hardware-test.mtgproxy` with a different laminate on each card, pressed as
**Holographic laminate**, shows them side by side before each is tuned on its own.

**Printed on.**

- [ ] **Metallic card stock** *(optional)*: choose the Metallic card stock paper, print
      the sheet on it, let it dry well. The marks print on the shiny surface: check the
      cutter reads them before pressing.
- [ ] **Holographic sticker paper** *(optional)*: print on it, stick it whole onto card
      stock the same size, smoothing out bubbles, then press and cut.

**Under a clear sticker** (foil cards from 1.15).

- [ ] *(optional)* Choose the Clear sticker paper, print sheet 1 of `foil-trial.mtgproxy`
      with the same foil chosen, **Cut sheet 1**, and stick each card on its foil card,
      edges lined up.

| Foil | Start F / S / P | Kept F / S / P | Marks read? | Grooves on the art? | Torn? | Cut clean? |
| --- | --- | --- | --- | --- | --- | --- |
| Holographic laminate | 10 / 5 / 1 | | | | | |
| Sparkle laminate | 10 / 5 / 1 | | | | | |
| Shattered glass laminate | 10 / 5 / 1 | | | | | |
| Gold laminate | 10 / 5 / 1 | | | | | |
| Clear gloss laminate | 11 / 5 / 1 | | | | | |
| Metallic card stock | 8 / 4 / 1 | | | | | |
| Holographic sticker paper | 10 / 5 / 1 | | | | | |
| Gold mirror card (sticker on top) | 16 / 5 / 1 | | — | | | |
| Silver mirror card (sticker on top) | 16 / 5 / 1 | | — | | | |
| Holographic card (sticker on top) | 14 / 5 / 1 | | — | | | |

**Card stock, laminated** cut kept (D / F / S / P): ______________

**Passes if:** the grooves follow the shapes in the art, catch the light, and don't tear
the foil; the cut goes cleanly through laminate and card; the pressing takes about as long
as the section said.

**If not:**

- Tearing: less force; faint: more force or 2 passes. What you set is kept for that foil.
- Grooves off the art by the same amount everywhere while the cut is right: the holders
  don't line up (1.13; see the gaps).
- Marks not read on metallic card stock: that foil can't be done that way with these
  marks; note it.
- The laminated cut not through: tune **Card stock, laminated** under *Cut › Material*.
  The starting values after the runs go in `Foil::starting_stylus` in `src/texture.rs`
  and `BUILT_IN` in `src/materials.rs`.

### End of Phase 3

- [ ] `cp ~/.config/magiccraft/settings.json ~/hardware-runs/settings-phase3.json`
- [ ] Home's **Getting set up** shows *6 of 6 done*.

## Phase 4: design features that cut or print

One quick run each, for the features most likely to behave differently on a real
machine. Those marked *no printer* can be done in Phase 1, after 1.12.

### 4.1 Layered vinyl from a picture *(no printer)*

- [ ] **New design**, import a logo or cartoon with three or four flat colours, about
      80 mm across. Select it and *Make the picture into layers of vinyl*: **Colours** 3,
      **Layers** **Stacked**, **Overlap** 0.5 mm. **Make the layers**.
- [ ] **A mat for each colour, with marks**. Under **Layering**, **Marks** **Squares**.
      *Cut › Material* **Adhesive vinyl** for each mat.
- [ ] **Cut mat 1** on the first colour's vinyl, then each next mat on its colour.
- [ ] Weed each, leaving its marks. Lift the top layer with transfer tape, lay it on the
      next with the marks matched, press, lift both onto the next, and peel off the marks.

**Passes if:** the layers line up with no gap showing anywhere, the overlap hidden.

Worst misalignment at the marks: ______ mm.

**If not:** the layers off by the same amount: the corner origin from mat to mat (1.3;
see the gaps). The marks are in `src/design/layering.rs`.

### 4.2 Stencil bridges *(no printer)*

- [ ] **New design**, **Add text** *OAB 48* in a heavy font, 40 mm high. In the
      inspector's **Stencil** section, **Bridges** 1.5 mm, **Each middle** **One**, and
      **Add the bridges**.
- [ ] Cut it from card stock or vinyl.

**Passes if:** every middle stays on by its bridge, and no bridge tears when the stencil
is lifted. Narrowest bridge that holds: ______ mm.

### 4.3 Text on a path *(no printer)*

- [ ] **New design**, a circle 60 mm across and a text *ROUND AND ROUND* 6 mm high. Select
      both and **Put the text on the path**.
- [ ] Cut it from vinyl, and weed it.

**Passes if:** every letter is cut cleanly where it's turned, small insides stay in, and
nothing tears. Smallest letter height that weeds cleanly: ______ mm.

### 4.4 A QR code cut from vinyl *(no printer)*

- [ ] *Templates…*, **QR code**, **Finish** **Cut from vinyl**, **Size** 40 mm. Note
      what it says each square is. **Add the QR code**, cut it from dark vinyl, weed it,
      and stick it on white card with its clear border free.

**Passes if:** the phone reads it. Each square: ______ mm. Weeding fiddly? ______

### 4.5 A monogram *(no printer)*

- [ ] *Templates…*, **Monogram**: **Style** **In a frame**, three **Initials**, **Weld
      into one piece**. **Add the monogram** and cut it from card stock.

**Passes if:** it comes off the mat as one piece, with nothing loose.

### 4.6 A rhinestone template *(no printer, optional)*

- [ ] **New design**, a heart 60 mm across, and in the inspector's **Rhinestone template**
      section choose the stones you have and **Make a template**.
- [ ] Cut it from template material with the blade (or the punch tool, 1.17).

**Passes if:** the small holes are round and clean, and the stones drop in without
falling through. Stones ______ Holes clean? ______

### 4.7 A drawing imported at size *(no printer)*

- [ ] An SVG with a 100 mm square at a known place on its page (export one with *Export
      the design…*, or draw it in another program), then
      `magiccraft cut ~/hardware-runs/square.svg --material copy-paper` with copy paper on
      the mat.

**Passes if:** the square is 100.0 mm, where the SVG's page puts it: ______ mm.

### 4.8 A traced picture, printed then cut

- [ ] **New design**, **Material** **Letter** under **Mat**. Import a picture of an
      object on a plain background. Under **Picture**, **Background** **Edges**; then in
      **Trace a cut outline**, **Make the cut outline**: an outline grouped with the
      picture, to print the picture and cut round it.
- [ ] Card stock, **Print the design**, **Cut the design**.

**Passes if:** the cut follows the printed edge all the way round with no white edge.

### 4.9 A pattern fill and a flattened piece

- [ ] **New design**, **Material** **Letter** under **Mat**: a star with **Print, then
      cut out** on and **Fill** **Stripes**; a circle with a word on it, both selected
      and **Flatten**ed.
- [ ] Card stock, **Print the design**, **Cut the design**.

**Passes if:** the stripes reach past the cut; the flattened piece is cut only round its
outside, with the word printed on it.

### 4.10 Transfer paper, mirrored *(optional)*

- [ ] A word with **Print, then cut out**, and in the Print step **Mirror, for
      sublimation or transfer paper**. Print it on transfer paper and cut it.

**Passes if:** it prints mirrored, the marks are still found, and the cut follows the
print.

### 4.11 Names from a list, drawn with the pen *(optional)*

- [ ] Put the pen back in holder 2, and choose **Pen** for **Holder 2** under *Tool
      holders*. *Templates…*, **Gift tags**; a text in Hershey Script on the first tag,
      **Draw with a pen**, grouped with it (Ctrl+G). *Make one for each line…* with three
      names.
- [ ] **Cut the design** on card stock.

**Passes if:** each tag has its name drawn on it, and the tags and their holes are cut
cleanly.

## After the runs: where the numbers go

| What you found | Where it goes |
| --- | --- |
| Card stock blade settings (1.5, 1.6) | `BUILT_IN` in `src/materials.rs`, and the README's "Blade starting points (AutoBlade)" |
| The laminated sheet's cut (1.6, 3.11) | `card-stock-laminated` in `BUILT_IN`, `src/materials.rs` |
| Other materials (1.6, 1.7, 1.17) | `BUILT_IN` in `src/materials.rs` |
| Each foil's stylus (1.15, 3.11) | `Foil::starting_stylus` in `src/texture.rs` |
| The sticker sheet's kiss cut (3.8) | `Kiss::default` in `src/design/sticker.rs` |
| Folds, pen, stylus, Heat Pen, Kraft, rotary, punch (1.8, 1.13–1.17) | `Tools::default` in `src/cutter/tools.rs` |
| Blade offset and overcut (1.3) | `CutSettings::default` in `src/cutter/gpgl.rs` |
| Registration marks, printer margin and bleed (2.4, 3.1, 3.3) | `LayoutSettings::default` in `src/layout.rs` |
| The Cameo 5's USB number, if it isn't 1140 (1.1) | `MODELS` in `src/cutter/gpgl.rs` |
| Anything that went wrong, and what fixed it | The README's Troubleshooting |

## Gaps found while writing this

Things the runs may need that the app doesn't do yet. None is fixed here.

1. **Kiss cut settings belong to each design.** A sticker sheet's kiss force, speed,
   depth and passes are kept in its design, not with the sticker paper, so what works
   has to be typed into every new sheet. They also start from other numbers than the
   **Sticker paper** material's own (force 10, depth 2 against force 14, depth 3), and
   they can only be tried by printing a sticker sheet: there's no test kiss cut.
2. **Folds, the pen and the Heat Pen have one setting for every material.** The fold's
   force and depth (or the scoring stylus's force and speed) can't differ between light
   and heavy card stock.
3. **No test press for a foil.** The texture is pressed into every card on the sheet; the
   README says to try a foil on a spare piece first, but the only way is a project with
   one card, a sheet of card stock for each try.
4. **No test cut with the Kraft or rotary blade.** A test cut always asks for the blade,
   so if the cutter reports the Kraft blade (or the rotary blade) in the holder, the tool
   check stops it with "… where the job needs the blade". A small design cut works.
5. **No correction for cuts measured from the mat's corner.** The calibration applies
   only to cuts lined up by registration marks. If the test cut doesn't land 10 mm in,
   nothing can be set for test cuts, designs on a mat, layered vinyl, tiles or foil cards
   under a sticker.
6. **No correction between the tool holders.** If the pen or stylus in holder 2 lands off
   from the blade in holder 1, nothing in the app moves one to match the other.
7. **Wait after reading the marks is only for card sheets in the app.** A printed design
   (stickers, a deck box, dividers) can wait for a sticky note to come off only from the
   command line: `magiccraft cut DESIGN.mcdesign --pause`. That works, but
   `magiccraft --help` lists `--pause` only for card sheets.
8. **A dry run in the app counts as done.** It ticks *Try a test cut* on Home, and a
   sheet's (or a mat's, a page's, a tile's) Cut box, as if it had cut. The command line's
   `test-cut --dry-run` doesn't tick anything.
9. **The command line's calibration uses the default marks.** `calibration-pdf`,
   `cut-calibration` and `calibrate` take only `--paper`, so if the marks have to be
   changed for the cutter to read them, calibrate in the app, which uses the project's.
10. **Cut as, from Textured foil, changes the paper in the printer.** **Cut as Card stock,
    laminated** sets the paper's material, so plain sheets printed on that paper are cut
    as laminated afterwards. The checklist uses a paper of its own for laminated sheets.
11. **One page of a design can't be reprinted from the app.** A design printed over
    several pages prints them all; one spoiled page can be reprinted only with
    `magiccraft print DESIGN.mcdesign --page N`.
