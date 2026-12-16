# MagicCraft's files

What MagicCraft saves, field by field, and how a file saved by one version is read by
another. This is the reference the app keeps to: a change to what it writes changes this
page in the same commit. The code is in `src/fileformat.rs`, and `tests/file_format.rs`
opens files saved by every release (kept in `tests/fixtures`) to hold it to that.

| File | Where | Format now |
| --- | --- | --- |
| [Project](#projects-and-designs) | `*.mtgproxy`, wherever you save it | 2.0 |
| [Design](#designs) | `*.mcdesign`, wherever you save it: a project with a design in it | 2.0 |
| [Settings](#settings) | `~/.config/magiccraft/settings.json` | 1.1 |
| [Collection](#collection) | `~/.local/share/magiccraft/collection.json` | 1.0 |
| [Crash copies](#crash-copies) | `~/.local/share/magiccraft/recovery/PID-N.json` | 1.0 |
| [Cut history](#cut-history) | `~/.local/share/magiccraft/history.json` | 1.0 |
| [Cards for offline use](#cards-for-offline-use) | `~/.local/share/magiccraft/offline/downloads/*.json` | 1.0 |
| [Hardware checklist](#hardware-checklist) | `~/.local/share/magiccraft/hardware-checklist.json` | 1.0 |

`~/.config` and `~/.local/share` are `$XDG_CONFIG_HOME` and `$XDG_DATA_HOME` when those
are set (inside the Flatpak, the sandbox's own). The cache (`~/.cache/magiccraft`) holds
downloads and images made from them, can be deleted at any time, and has no format to
keep. Cards downloaded for offline use are kept in `~/.local/share/magiccraft/offline`
instead, so deleting the cache leaves them.

Every file is JSON, in UTF-8. Lengths are in millimetres unless a field says otherwise,
angles in degrees, and colours are `[red, green, blue]`, each 0 to 255. A field marked
*left out when* isn't written when it has that value, and reads as that value when it's
missing. A field missing from a file reads as its default, so a file only needs the fields
that aren't.

## Versions

Every file starts with its version, as two numbers:

```json
{
  "format": 2,
  "format_minor": 0,
  ...
}
```

`format` is the major version and `format_minor` the minor one. A file without them is
1.0: nothing saved before 0.3.0 had `format_minor`, and settings, the collection and
crash copies had no version at all. The cut history and the cards for offline use are new
in 0.3.0, and always have them.

When MagicCraft opens a file:

- **An older major version** is brought up to date before it's read, one major version
  at a time, by the steps in `STEPS` in `src/fileformat.rs`. Each step turns a file of
  one version into the next, as JSON, so it never needs the old version's code. Every
  step is tested, and so is the whole run from each release's own files.
- **A newer major version** isn't opened. A project or design says *NAME was saved by a
  newer version of MagicCraft. Update MagicCraft to open it.* Settings from a newer
  version can't be read either: the app starts from its defaults and says so, and the
  first time it saves its own, it keeps the newer ones beside them (see
  [Saving](#saving)). A crash copy from a newer version is left where it is.
- **A newer minor version of the same major version** opens. A minor version only adds
  fields an older version can do without, so the older one reads the rest as it always
  did. The fields it doesn't know are kept and written back when the file is saved:
  under the same keys, and in a list of things with an `id` (a design's shapes, your
  materials) on the thing with the same `id`, wherever it has moved. A field added to the
  things in a list without ids (a project's cards, your papers, the sheets' progress)
  can't be followed once the list changes, and is dropped. The file is saved as the
  version that saves it, with that version's `format_minor`.

A change to a format is a new minor version when an older version that ignores it still
reads everything else rightly: a new field with a default that leaves the file meaning
what it did. Anything else is a new major version, with a step to bring older files up to
it: a field removed, renamed or measured differently, a default that changes, or
something an older version would quietly drop and so lose when it saves (as designs would
be to 0.2.0, which opens one as an empty card project).

To change a format: add the step to `STEPS` (for a new major version) and a test for it,
change the version in `Kind::current`, describe the change here and in
[History](#history), and add the files the new version saves to `tests/fixtures`.

### History

| Format | Saved by | What changed |
| --- | --- | --- |
| Project 1 | 0.1.0 | The first: `cards`, `layout`, `cut_lines`. |
| Project 1 | 0.2.0 | Added `two_sided_faces`, `proxy_mark`, `progress`, `source` and each card's `playtest`. |
| Project 1 | 0.3.0, before it was released | Added `design` (`.mcdesign` files) and `texture`. |
| Project 2 | 0.3.0 | Added `format_minor`, `cut_material` for a card project, and a design's `symmetry`. The step from 1: a textured-foil project from before there was a choice of foils named only how the foil went on (`laminate`, `stock` or `sticker`), and is given the foil it was (`holo-laminate`, `metallic-stock` or `gold-mirror`). Nothing else changes. |
| Settings 1 | 0.1.0 on | `format` and `format_minor` written from 0.3.0. Fields are added with defaults, so every version reads every other's. |
| Settings 1.1 | 0.3.0 | Added `stock`, and each paper's `stock`; the cut settings' `kiss`, and each material's `kiss` and `folds`; and `cutter`. |
| Collection 1 | 0.2.0 on | `format` and `format_minor` written from 0.3.0. |
| Crash copy 1 | 0.2.0 on | `format` and `format_minor` written from 0.3.0; the project inside has its own version. |
| Cut history 1 | 0.3.0 | The first. |
| Cards for offline use 1 | 0.3.0 | The first. |
| Hardware checklist 1 | 0.3.0 | The first. |

0.1.0 and 0.2.0 refuse a project or design of format 2 (*was made by a newer version of
the app*); the file they saved is kept beside it the first time 0.3.0 saves over it.
They read settings, collections and crash copies saved by 0.3.0, as those are still
format 1.

## Saving

Every file is saved whole or not at all. It's written to a new file in the same folder
(`.NAME.PID.tmp`), flushed to the disk and given the old file's permissions, then renamed
over the old file, and the folder is flushed so the rename stays. A crash or power cut
partway leaves the old file as it was. A file reached through a symbolic link is saved
where the link points, and the link stays.

When the file being saved over says it's in another version of its format, it's copied
beside it first, as it was: `Deck.mtgproxy` saved over a format 1 file keeps it as
`Deck.format-1-backup.mtgproxy`, and a format 2.3 one as
`Deck.format-2.3-backup.mtgproxy`. That happens once, as the file is then in this
version's format; a copy already there isn't replaced, and the next is
`Deck.format-1-backup-2.mtgproxy`. Projects, designs, settings, the collection and the cut
history are kept this way. A file there that isn't one of the app's (not JSON) is saved over as before.

## Projects and designs

A project of cards, `.mtgproxy`. A [design](#designs) is the same file with a `design`
in it, saved as `.mcdesign`.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `format`, `format_minor` | number | 1, 0 | The [version](#versions): 2 and 0 now. |
| `cards` | list of [cards](#cards) | `[]` | The cards, in the order they print. |
| `layout` | [layout](#layout) | | How the cards go on the sheets. |
| `cut_lines` | true/false | false | Thin outlines printed round each card, for cutting by hand. |
| `two_sided_faces` | true/false | false, *left out when* false | Double-faced cards print with the back face behind the front, on the back of the sheet, rather than each face as a card of its own. New projects have it on; files from before 0.2.0 don't, so their sheets stay as they were. |
| `proxy_mark` | `"off"`, `"front"` or `"back"` | `"off"`, *left out when* off | A small PROXY label at the bottom of each card's front, or of whatever prints behind it. |
| `progress` | list of [sheet marks](#sheet-marks) | `[]`, *left out when* empty | What's been done to each sheet, from the first; sheets past the end have nothing done. |
| `source` | [deck source](#deck-source) | none, *left out when* none | The deck the cards came from. |
| `design` | [design](#designs) | none, *left out when* none | A design of your own: the file is a design rather than cards. |
| `texture` | [texture](#texture) | none, *left out when* none | Grooves pressed into foil over the printed cards. |
| `cut_material` | text | none, *left out when* none | The [material](#materials) a card project is cut from, by id, when it isn't the one the paper in the printer is cut as: set by **Cut as** under Textured foil. A design's is in the design. |

### Cards

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `name` | text | required | The card's name. |
| `image` | path | required | Its picture. Relative to the project's folder when the picture is in that folder (or below it), absolute otherwise. A picture in the app's folders from before it was renamed (`…/mtg-proxy-printer/…`) is found in the new ones. |
| `copies` | number | required | How many print. |
| `set`, `number` | text | none, *left out when* none | The printing: its set code and collector number. |
| `default_printing` | true/false | false, *left out when* false | The list didn't name a printing, so this is the one picked. |
| `token` | true/false | false, *left out when* false | A token, emblem or the like that the other cards make. |
| `playtest` | [playtest card](#playtest-card) | none, *left out when* none | A card the app drew, and what it says, to change it later. |

The two faces of a double-faced card are two entries, the back right after the front,
with the same `set` and `number`.

#### Playtest card

`name`, then each of `cost` (`"{1}{U}"` or `"1U"`), `type_line`, `text` (a paragraph a
line, symbols in braces), `flavor` and `pt` (power and toughness, loyalty or defense) as
text, *left out when* empty; `art`, a path to the art box's picture, *left out when* none;
and `low_ink`, drawn black on white with no frame, *left out when* false.

### Layout

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `paper` | `"letter"`, `"a4"` or `"legal"` | `"letter"` | The sheet's size. |
| `orientation` | `"auto"`, `"portrait"` or `"landscape"` | `"auto"` | Auto takes whichever fits more cards. |
| `card` | `"mtg"`, `"poker"` or `"japanese"` | `"mtg"` | 63 × 88 mm, 2.5 × 3.5 in, or 59 × 86 mm. |
| `corner_radius_mm` | number or null | null | The cards' corners; null for the card size's own. |
| `bleed_mm` | number | 1.0 | How far each image reaches past its card's edge. |
| `gap_mm` | number | 2.0 | Between cards. |
| `reg_inset_mm` | number | 8.0 | The registration marks' distance in from the sheet's edges. |
| `reg_thickness_mm` | number | 0.5 | The marks' line thickness. |
| `reg_length_mm` | number | 0.0 | The marks' arms; 0 for the longest that fits, up to 20 mm. |
| `reg_clearance_mm` | number | 2.0 | Kept clear between the marks and the cards. |
| `printer_margin_mm` | number | 3.0 | The edge of the sheet the printer can't print on. |

### Sheet marks

`front`, `back` and `cut`, each true when that's been done to the sheet, and *left out
when* false: `{"front": true}` is a sheet with its front printed. `{}` is a sheet with
nothing done.

### Deck source

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `from` | text | required | The deck's link, or the path of its card list file. |
| `skip_basics` | true/false | false, *left out when* false | Basic lands were left out. |
| `skip_owned` | true/false | false, *left out when* false | Cards in your collection were left out. |
| `printing` | [printing choice](#printing-choice) | Scryfall's, any frame, *left out when* that | How printings were picked for cards the list didn't name one of. |

#### Printing choice

`prefer`: `"scryfall"` (Scryfall's own pick), `"oldest"` or `"newest"`, default
`"scryfall"`; `regular_frame`: only printings in a regular frame, default false.

### Texture

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `foil` | text | `"holo-laminate"` | `holo-laminate`, `sparkle-laminate`, `shatter-laminate`, `gold-laminate`, `clear-laminate`, `metallic-stock`, `holo-sticker-paper`, `gold-mirror`, `silver-mirror` or `holo-card`. |
| `follow_art` | true/false | true | Grooves along the edges of the shapes in the art. |
| `detail` | number | 6 | How many of the art's edges, 1 (only the strongest) to 10. |
| `pattern` | text | `"none"` | `none`, `lines`, `crosshatch`, `waves`, `rings`, `rays`, `swirl` or `hammered`. |
| `spacing` | number | 1.5 | Between the pattern's lines. |
| `angle` | number | 45 | The pattern's angle, anticlockwise. |
| `area` | text | `"card"` | Where the grooves go: `card`, `gold` (where the card is gold), `art` (inside the art box) or `frame` (outside it). |
| `margin` | number | 1.0 | Kept clear inside the cut line. |

## Designs

A design file is a project whose `design` is this, usually with no cards. Positions are
measured from the top-left corner of the mat, x across and y down.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `shapes` | list of [shapes](#shapes) | `[]` | From the back to the front. |
| `mat` | `"12x12"`, `"12x24"` or `"none"` | `"12x12"` | The mat, or none to cut from the roll. |
| `material` | `{"w", "h"}` | 304.8 × 304.8 | The material's width and height. |
| `inches` | true/false | false, *left out when* false | Measured in inches on screen (the file is always in millimetres). |
| `snap` | true/false | true | Moving and sizing snap to the grid and other shapes. |
| `next_id` | number | 1 | The next shape or group id to give out. |
| `nest` | `{"spacing", "turns"}` | 2.0, `"quarter"`, *left out when* that | Nesting: the gap between pieces, and turns of `none`, `quarter` or `eighth`. |
| `tiling` | `{"on", "overlap", "join"}` | false, 10.0, `"marks"`, *left out when* that | Cut in tiles the size of the material, overlapping by `overlap`, joined by `marks` or `tabs`. |
| `weeding` | `{"box", "margin", "lines", "spacing"}` | false, 5.0, false, 40.0, *left out when* that | A weeding box `margin` out from the design, and lines through the waste no more than `spacing` apart. |
| `mirror_cut` | true/false | false, *left out when* false | Cut mirrored, for iron-on. |
| `mirror_print` | true/false | false, *left out when* false | Printed (and so cut) mirrored, for sublimation and transfer paper. |
| `bleed` | number | 1.0, *left out when* 1.0 | How far printed shapes print past their cut line. |
| `pages` | number | 1, *left out when* 1 | How many pages it prints on, side by side along the canvas. |
| `stickers` | [stickers](#stickers) | none, *left out when* none | Made into a sticker sheet. |
| `cut_material` | text | none, *left out when* none | The [material](#materials) it's cut from, by id. |
| `mats` | list of [mat plans](#mat-plans) | `[]`, *left out when* empty | How it's split across mats, once changed by hand. |
| `by_colour` | true/false | false, *left out when* false | Cut on a mat for each colour. |
| `layer_marks` | `{"on", "shape", "size", "distance"}` | false, `"square"`, 6.35, 6.35, *left out when* that | Marks cut on every colour's mat to line layers up: `square` or `cross`, `size` across, `distance` out from the design. |
| `guides` | `{"lines", "hidden", "locked"}` | none, *left out when* none | Guides dragged out of the rulers: `lines` is a list of `{"x": mm}` (a line down the canvas) and `{"y": mm}` (across it); `hidden` and `locked` are *left out when* false. |
| `symmetry` | `{"on", "count", "mirror", "centre", "join"}` | false, 6, true, none, `"group"`, *left out when* that | Mirror symmetry: drawing repeats round a centre when `on`, `count` round it (2 to 24), each with a twin mirrored across its sector's line when `mirror`; `centre` is `[x, y]`, or the middle of the material when it's left out; the copies are grouped (`group`) or welded into one outline (`weld`). Only the canvas reads it. |

### Shapes

Every shape has these, and then the fields of its [kind](#kinds) beside them.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `id` | number | required | Its own number, never shared with another shape or a group in the design. |
| `name` | text | required | As the Layers list shows it. |
| `type` | text | required | Its [kind](#kinds). |
| `x`, `y` | number | required | Where its middle is. |
| `rotation` | number | 0, *left out when* 0 | Turned clockwise. |
| `sx`, `sy` | number | 1, *left out when* 1 | Stretched across and down; less than 0 mirrors it. |
| `colour` | colour | required | Its colour, which is also the material it's cut from with a mat for each colour. |
| `op` | text or object | `"cut"` | `"cut"`, `"score"` (a fold), `"draw"` (with a pen), or `{"perforate": {"cut": mm, "gap": mm}}`, dashes `cut` long with `gap` left between them. |
| `group` | number | none, *left out when* none | Shapes with the same group move together. |
| `attach` | number | none, *left out when* none | Shapes attached together are cut on one mat where they are. |
| `hidden`, `locked` | true/false | false, *left out when* false | |
| `made_from` | list of shapes | `[]`, *left out when* empty | The shapes Unite, Subtract, Intersect or Exclude made it from, in its own frame, to take it apart again. |
| `left_out` | list of numbers | `[]`, *left out when* empty | The pieces of its outline Contour leaves out, counted from 0 in the order the outline draws them. |
| `warp` | `{"style", "amount"}` | none, *left out when* none | Bent: `arch`, `bulge`, `pinch`, `wave`, `flag` or `rise`, by `amount` percent, -100 to 100. |
| `print` | true/false | false, *left out when* false | Printed in its colour, then cut where it printed. |
| `parts` | list of shapes | `[]`, *left out when* empty | The shapes flattened into it, placed as on the mat: they print, and only its outline cuts. |
| `pattern` | [pattern](#patterns) | none, *left out when* none | Printed with a pattern over its colour. |
| `hatch` | `{"spacing", "angle", "crosshatch", "outline"}` | none, *left out when* none | A shape drawn with a pen, filled with lines `spacing` apart (0.6) at `angle` (45, anticlockwise from across the mat), crossed when `crosshatch` (false, *left out when* false), with its `outline` drawn too (true). |

#### Kinds

Each kind's size is before the shape is stretched or turned, and its outline is centred on
the shape's middle.

| `type` | Fields |
| --- | --- |
| `rect` | `w`, `h`, and `corner`, the corners' radius (0, *left out when* 0). |
| `ellipse` | `w`, `h`. |
| `polygon` | `w`, `h`, `sides`. |
| `star` | `w`, `h`, `points`, and `inner`, how far out the inner corners are, 0 to 1. |
| `heart` | `w`, `h`. |
| `line` | `length`: a straight line across. |
| `path` | `d`: any outline, as [path data](#path-data). |
| `text` | [Text](#text). |
| `image` | [A picture](#pictures). |
| `figure` | A shape from the library that keeps its settings: `form` (`arrow`, `double_arrow`, `chevron`, `ring`, `frame`, `crescent`, `cross`, `scallop`, `flower`, `gear`, `banner`, `bubble`, `parallelogram` or `trapezoid`), `w`, `h`, `amount` (its one measure, 0 to 1: an arrow's thickness, a ring's width) and `number` (scallops, petals or teeth; 0, *left out when* 0). |

#### Path data

An outline is written as SVG path data, in millimetres: `M x y` moves to a point, `L x y`
draws a line to it, `Q cx cy x y` a quadratic curve, `C c1x c1y c2x c2y x y` a cubic one,
and `Z` closes the piece. Points are absolute, to four decimal places. Several `M`s make
several pieces, such as a letter and its holes. The app reads the rest of SVG's path data
too (relative points, `H`, `V`, `S`, `T` and arcs) but writes only these.

#### Text

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `text` | text | required | The words, a line each. |
| `font` | text | required | The font family's name: an installed font, or Hershey Sans, Serif or Script. |
| `size` | number | required | The height of the font's em. |
| `bold`, `italic` | true/false | false, *left out when* false | |
| `letter` | number | 0, *left out when* 0 | Space added between letters (less than 0 pulls them closer). |
| `line` | number | 1, *left out when* 1 | Space between lines, as a multiple of the font's own. |
| `align` | `"left"`, `"centre"` or `"right"` | `"left"`, *left out when* left | |
| `curve` | number | 0, *left out when* 0 | Round a circle: the degrees of arc the text takes, arching up above 0 and down below it. |
| `path` | `{"d", "at", "centred", "side", "flip"}` | none, *left out when* none | Set along an outline: `d` is the [path data](#path-data), in the text's own space before it's centred; `at` how far along it the text starts (or has its middle when `centred`), as a percentage of its length; `side` `above`, `on` or `below` it; `flip` to its other side, the other way. All but `d` are *left out when* 0, false or above. |

#### Pictures

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `data` | text | required | The PNG or JPG file as it was, in base64. |
| `px` | `[width, height]` | required | Its size in pixels, the right way up. |
| `w`, `h` | number | required | Its size on the mat. |
| `background` | `{"remove", "colour", "tolerance"}` | `"keep"`, white, 12, *left out when* that | Its background taken out: `keep`, `edges` (the colour round its edges) or `colour` (one colour everywhere), within `tolerance`, 0 to 100. |
| `trace` | `{"by", "threshold", "colour", "tolerance", "detail", "smoothing", "outer"}` | `"lightness"`, 50, black, 20, 50, 50, false, *left out when* that | How it was last traced: round parts darker than `threshold` (`lightness`), near `colour` (`colour`) or everything left without the background (`shape`); `detail` and `smoothing` 0 to 100; only the outer edge when `outer`. |
| `layers` | `{"colours", "stacked", "overlap", "smallest", "dropped", "merged", "order"}` | 4, true, 0.5, 2.0, `[]`, `[]`, `[]`, *left out when* that | Made into layers of vinyl: flattened to `colours` (2 to 8), each layer reaching `overlap` under those above when `stacked`, pieces under `smallest` square millimetres given to the colour round them; colours left out, colours merged (`[colour, into]`), and the layers' order from the bottom, once changed. |

#### Patterns

`style` (`stripes`, `dots`, `checks`, `plaid`, `zigzag`, `glitter` or `picture`),
`colour` (the pattern's own, over the shape's), `size` (how far one repeat goes across),
`angle` (clockwise, on top of the shape's turn; 0, *left out when* 0) and, for a picture,
`picture`, the path to its file.

#### Stickers

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `border` | number | 3.0 | How far the printed border reaches past each printed shape. |
| `border_colour` | colour | white | |
| `sheet` | text | `"kiss"` | After the kiss cuts: nothing (`kiss`), the sheet cut out round them (`around`), or each sticker cut right out instead (`through`). |
| `margin` | number | 5.0 | Left round the stickers when the sheet's cut out. |
| `gap` | number | 2.0 | Between copies when the page is filled. |

The kiss cut's settings are the material's (`kiss` in the [cut settings](#cut-settings)). A
design saved while 0.3.0 was being made may have its own `kiss` here; it isn't read, and
isn't saved again.

#### Mat plans

Each mat: `colour`, the colour of the material to load; `material`, a [material](#materials)
id when it isn't the design's own (*left out when* none); and `pieces`, each
`{"shapes": [ids], "x", "y", "colour"}`: the shapes it's made of, where the top-left corner
of the box round them goes on the mat, and the colour it was when it was placed there.

## Settings

The settings that belong to the computer rather than a project. Each part reads as its
defaults where the file doesn't have it, so settings from any version read in any other.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `format`, `format_minor` | number | 1, 0 | The [version](#versions): 1 and 1 now. |
| `cut` | [cut settings](#cut-settings) | | The blade, the other tools and the cutter's calibration. |
| `print` | [print settings](#print-settings) | | The printer, the papers and the card backs. |
| `scan` | `{"even_any"}` | false | Even out the scanner lamp's light however much it varies. |
| `theme` | `{"appearance", "density", "prefer_dark", "reduced_motion"}` | `"System"`, `"Comfortable"`, false, false | The app's look: `appearance` is `System`, `Light`, `Warm`, `Dim`, `Dark` or `HighContrast`, `density` `Comfortable` or `Compact`. All four are needed: without one, the whole file reads as the defaults. |
| `recent` | list of paths | `[]` | The projects opened last, newest first, up to 8. |
| `skip_basics`, `skip_owned` | true/false | false | Leave basic lands, or the cards you own, out when finding cards. |
| `printing` | [printing choice](#printing-choice) | | For cards a list doesn't name a printing of. |
| `list_format` | text | `"printings"` | The card list last exported: `printings`, `names`, `cube_cobra` or `csv`. |
| `setup` | `{"hidden", "cutter_found", "test_cut", "calibrated", "backs_aligned", "color_checked"}` | all false | The setup checklist on Home: hidden, and each step done. |
| `updates` | `{"off"}` | false, *left out when* false | Don't look for a new version when the app starts. |
| `stylus` | `{"force", "speed", "tool_holder", "passes"}` | 12, 5, 2, 1 | The stylus for textured foil: the holder it's in (each foil's force, speed and passes start from their own). |
| `foil_stylus` | list of `{"foil", "force", "speed", "passes"}` | `[]`, *left out when* empty | The stylus as you've set it for a foil, where that isn't how the foil starts. |
| `pause_after_marks` | true/false | false | Wait after the cutter reads a sheet's marks. |
| `materials` | list of [materials](#materials) | `[]`, *left out when* empty | Your own materials, and your changes to the built-in ones. |
| `cut_material` | text | none, *left out when* none | The material the blade settings were filled in from, by id. |
| `cutter` | text | none, *left out when* none | The cutter chosen in the Cut step when more than one was found: `usb:` and its serial number (or its bus and device numbers), or `bluetooth:` and its address. Without it, a cutter on USB is used, then a paired one over Bluetooth. |
| `stock` | list of [stock](#stock) | `[]`, *left out when* empty | How much you have of each material you keep count of, each with its material's `id`. |

### Cut settings

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `force` | number | 30 | 1 to 33. |
| `speed` | number | 10 | 1 to 30. |
| `depth` | number | 7 | The AutoBlade's depth, 0 to 10. |
| `autoblade` | true/false | true | |
| `passes` | number | 2 | |
| `tool_holder` | number | 1 | The holder the blade is in. |
| `blade_offset_mm` | number | 0.9 | |
| `overcut_mm` | number | 1.0 | |
| `mat` | `"12x12"`, `"12x24"` or `"none"` | `"12x12"` | |
| `track_enhancing` | true/false | false | |
| `offset_x_mm`, `offset_y_mm` | number | 0 | Calibration: moves the cuts right and down. |
| `stretch` | four numbers | `[0, 0, 0, 0]` | Calibration: stretch and skew, as `cutpaths::Correction` takes them. |
| `tools` | object | | `cutter` and `other_holder`, what's in the blade's holder and the other one (`blade`, `kraft`, `rotary`, `punch`, `pen`, `stylus` or `heat_pen`; `blade` and `pen`), and the force and speed of each: `score_force` 10 and `score_depth` 1 (folds scored with the blade), `pen_force` 18, `pen_speed` 10, `stylus_force` 20, `stylus_speed` 5, `kraft_force` 33, `kraft_speed` 3, `rotary_force` 25, `rotary_speed` 3, `punch_force` 30, `punch_speed` 3, `heat_pen_force` 10, `heat_pen_speed` 3. |
| `kiss` | `{"force", "speed", "depth", "passes"}` | 14, 8, 3, 1, *left out when* so | The kiss cut, through a sticker but not its backing, as the chosen material has it: sticker paper's to start. |

### Print settings

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `printer` | text | `""` | The CUPS queue; empty for the system's default printer. |
| `quality` | `"draft"`, `"normal"` or `"high"` | `"high"` | |
| `paper` | [paper](#papers) | card stock | The paper in the printer. |
| `papers` | list of [papers](#papers) | `[]` | The others. |
| `backs` | `{"enabled", "flip", "nudge_x_mm", "nudge_y_mm", "image"}` | false, `"side_to_side"`, 0, 0, null | Card backs on the backs of the sheets: the sheets turned `side_to_side` or `top_to_bottom`, every back moved right and down by the nudges, and an image of your own (null for the standard back). |
| `ink` | `{"set_price", "set_pages"}` | 0, 0 | A set of ink, one of each colour, and the pages it prints; 0 when not known. |

Settings saved before papers were kept apart (before 0.1.0) had a `media_type` and a
`color` straight under `print`, and no `paper`; they're read as one paper with those.

#### Papers

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `name` | text | `"Card stock"` | |
| `media_type` | text | `"stationery-heavyweight"` | The paper type the printer is told: one of its own, or empty for its default. |
| `media_type_name` | text | `""`, *left out when* empty | What the printer calls that type. |
| `color` | `{"brightness", "contrast", "saturation", "measured"}` | 0, 0, 0, none | Colour changes, each -50 to 50; `measured` (*left out when* none) is what a colour measurement found: `points`, three lists of 17 (red, green and blue, in 1/256ths of a level) and its own `saturation`. |
| `measured` | object | none, *left out when* none | What the last colour measurement on it found: `at` (seconds since 1970), `white`, `unevenness`, `cards` and `report`, lines of plain words. |
| `chart` | object | none, *left out when* none | The colour chart last printed on it, waiting for its scan: its `layout`, the `check` colour settings, and the real `cards` on it (`name`, `image`). |
| `lamp` | object | none, *left out when* none | The scanner's lamp, calibrated from a blank sheet of it: `at`, the scan's `width` and `height`, `across` (`step` and per-channel `coef`), `white`, `unevenness`, `down`, `patchiness` and `left_out`. |
| `price` | number | 0, *left out when* 0 | A sheet's price; 0 when not known. |
| `material` | text | none, *left out when* none | The [material](#materials) it's cut as, by id. |
| `stock` | [stock](#stock) | none, *left out when* none | How many sheets of it you have, when you keep count; with no `id`. |

### Materials

`id` (a built-in material's own, such as `card-stock`, or `own-1` and on for yours),
`name`, `tool` (`autoblade`, `ratchet`, `kraft` or `rotary`), `holder`, `depth` (0 to
10), `force` (1 to 33), `speed` (1 to 30), `passes`; `kiss`, its kiss cut, as in the
[cut settings](#cut-settings) (*left out when* it's as the material starts: a built-in
material's blade settings as they come, or sticker paper's for one of yours); and
`folds`, `{"score_force", "score_depth", "stylus_force", "stylus_speed"}`, how folds are
scored in it, as those fields of the cut settings' `tools` (*left out when* they're as
every material starts, 10, 1, 20 and 5). A built-in material listed here is your change
to it.

### Stock

How much there is of a material or a paper: sheets, counted, or a roll, by the length
left.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `id` | text | `""`, *left out when* empty | The [material](#materials) it is, in `stock`; a paper's has none. |
| `sheets` | number | 0, *left out when* a roll | Sheets left. |
| `roll` | `{"length", "width"}` | none, *left out when* none | A roll instead of sheets: the length left on it, and its width. |
| `low` | number | 5 sheets or 500 mm, *left out when* that | Running low at this much or less, in sheets or millimetres of the roll. |

```json
{"id": "vinyl", "roll": {"length": 1450.0, "width": 304.8}, "low": 600.0}
```

## Collection

```json
{"format": 1, "format_minor": 0, "cards": {"lightning bolt": 4, "delver of secrets": 2}}
```

`cards` is how many of each card you own, by its name, or its front face's for a
double-faced card, in lower case. Importing a collection replaces the whole file.

## Crash copies

While a project has unsaved changes, the app keeps a copy of it in `recovery`, named for
the app's process and the project's tab: `PID-N.json`.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `format`, `format_minor` | number | 1, 0 | The copy's own [version](#versions): 1 and 0 now. |
| `path` | path or null | null | The file the project was opened from or last saved to. |
| `name` | text or null | null | A name for a project never saved, such as its deck's. |
| `project` | [project](#projects-and-designs) | required | The project as its own file has it, with its own `format` and `format_minor`, read the same way; image paths are all absolute. |

The next start opens the copies left by an app that isn't running any more, and deletes
them; one it can't read, such as a newer version's, is left where it is.

## Cut history

Each real cut and print, kept once it ends, oldest first: dry runs aren't kept. The newest
1000 are kept, the oldest going as new ones come, and a note is at most 1000 characters,
so the file stays under a megabyte or so. Saved on one line.

```json
{"format": 1, "format_minor": 0, "jobs": [{"id": 1, "kind": "cut", "at": 1796000000, ...}]}
```

Each job:

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `id` | number | 0 | Its own number, never given to another job. |
| `kind` | `"cut"` or `"print"` | `"cut"` | |
| `at` | number | 0 | When it started, in seconds since 1970. |
| `took` | number | 0 | How long it took, in seconds, from choosing it to its end, loading the mat included. |
| `name` | text | `""` | The project or design's name, as its tab had it; empty for a test cut with nothing open. |
| `file` | path | none, *left out when* none | Its file, if it had been saved. |
| `what` | text | `""` | What was cut or printed, in words: `Mat 2 of 3`, `Tile 1 of 4`, `Page 2 of 2`, `Sheet 3`, `The test card`, `Fronts of sheets 1 to 3`. |
| `material` | `{"id", "name"}` | none, *left out when* none | The [material](#materials) it was cut from, and its name then. |
| `paper` | text | none, *left out when* none | The paper a print went on, by name. |
| `steps` | list of `{"doing", "tool", "holder", "force", "speed", "depth", "passes"}` | `[]`, *left out when* empty | Each tool's part, in the order they went: what it did (`Cutting`, `Scoring the folds`), the tool (as in [cut settings](#cut-settings)' `tools`), its holder, force, speed and passes, and the AutoBlade's `depth` (*left out when* the tool set none). |
| `blade` | [cut settings](#cut-settings) | none, *left out when* none | The cut settings it was cut with. Using them again takes all but the calibration and the mat. |
| `ended` | `"finished"`, `"stopped"` or `"failed"` | `"finished"` | Finished (a print sent to the printer), stopped part way by you, or failed. |
| `problem` | text | `""`, *left out when* empty | What went wrong, when it failed. |
| `note` | text | `""`, *left out when* empty | Your note on how it went. |

## Cards for offline use

A set, a Cube Cobra cube or a project's cards downloaded to add and print with no
internet, each in a file of its own in `offline/downloads`: `set-mh3.json`,
`cube-ID.json` or `project-NAME.json`, the name in lower case with anything but letters
and digits made a `-`. Their images are beside them in `offline/images`, named as the
cache names them (`SET-NUMBER-FACE.png`, the face 0 for the front), with the standard card
back, and shared between the downloads. These are kept apart from the cache, so deleting
the cache leaves them. A download is saved on one line, before its images come and again
once they're done; one saved over isn't kept beside it, as it can always be downloaded
again.

```json
{"format": 1, "format_minor": 0, "of": "set", "key": "mh3", "name": "Modern Horizons 3", "at": 1796000000, ...}
```

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `format`, `format_minor` | number | 1, 0 | The [version](#versions): 1 and 0 now. |
| `of` | `"set"`, `"cube"` or `"project"` | `"set"` | What was downloaded. |
| `key` | text | `""` | The set's code, the cube's id on Cube Cobra (as its link has it), or the project's name. |
| `name` | text | `""` | The set's or cube's name, or the project's. |
| `at` | number | 0 | When it was downloaded, in seconds since 1970. |
| `complete` | true/false | false | Every image came. False while it's downloading, and when it was stopped part way or an image failed. |
| `tokens` | true/false | false | The tokens, emblems and the like its cards make came too. |
| `list` | list of `{"count", "name", "set", "number", "id"}` | `[]`, *left out when* empty | A cube's list: how many of each card, its name, and its set, collector number and Scryfall id where Cube Cobra gave them (each *left out when* it didn't). |
| `cards` | list of [cards](#downloaded-cards) | `[]` | Its cards, and the tokens they make. |

### Downloaded cards

What adding, searching and choosing printings need of each card, from Scryfall.

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `id` | text | `""` | Scryfall's id for the printing. |
| `oracle_id` | text | `""`, *left out when* empty | Scryfall's id for the card, the same in every printing. |
| `name` | text | `""` | Its name; a double-faced card's is both faces', as `Front // Back`. |
| `set`, `set_name`, `number` | text | `""` | Its set's code and name, and its collector number. |
| `released` | text | `""`, *left out when* empty | When the printing came out, as `2024-06-14`. |
| `type_line` | text | `""`, *left out when* empty | Its type line, for searching by type. |
| `faces` | list of `{"name", "image"}` | `[]` | The faces that print, front first, each with the address of its PNG. |
| `parts` | list of text | `[]`, *left out when* empty | The Scryfall ids of the tokens, emblems and the like it makes. |
| `token` | true/false | false, *left out when* false | A token, emblem or the like, which searches leave out unless they ask for a type or set. |
| `promo` | true/false | false, *left out when* false | A promo, a boxed drop, a reprint on The List or the like, which choosing the oldest or newest printing passes over. |
| `special_frame` | true/false | false, *left out when* false | A showcase, borderless, extended-art, full-art or inverted frame, which *Regular frames only* passes over. |

## Hardware checklist

What you've done and written down in **Set up the cutter and printer**, the walkthrough of
[the hardware checklist](hardware-checklist.md), step by step. Saved as you go, a line to
each field. The steps are known by the ids the checklist gives them (`test-cut`,
`colour-test`), so a step keeps its results when the checklist moves it or renumbers it,
and results for a step the checklist no longer has are kept and exported at the end.

```json
{
  "format": 1,
  "format_minor": 0,
  "at": "test-cut",
  "steps": {
    "test-cut": {"outcome": "passed", "done": ["Run it:"], "values": {"Notes": "Clean cut."}, "changed": 1796000000}
  }
}
```

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `format`, `format_minor` | number | 1, 0 | The [version](#versions): 1 and 0 now. |
| `at` | text | `""`, *left out when* empty | The step on show when it was last open, by its id, to come back to. |
| `steps` | map of step ids to [step results](#step-results) | `{}` | Each step that has anything done or written down. |

### Step results

| Field | Type | Default | What it is |
| --- | --- | --- | --- |
| `outcome` | `"passed"`, `"failed"` or `"skipped"` | none, *left out when* none | How it went, once you've said. |
| `done` | list of text | `[]`, *left out when* empty | The things to do that are ticked, each by its first 60 characters (`"Turn on the Cameo."`), so a tick stays with its line when lines are added before it. |
| `values` | map of text to text | `{}`, *left out when* empty | What's written in the step: a blank by the words before it (`"Found the marks after"`), a table's cell by its row and column (`"Fine / Depth"`, and `"Table 2: Fine / Depth"` for a step's second table), and `"Notes"`. Each at most 4000 characters. A *Yes / No* to choose, in a table or after words (`"Stops between pieces"`), is `"yes"` or `"no"`. |
| `changed` | number | 0 | When anything in it last changed, in seconds since 1970. |

## The tests

`tests/fixtures` has files saved by each release with its own code:

- `0.1.0` and `0.2.0`: a project, the settings, and from 0.2.0 a collection and a crash
  copy, each made by the tagged release.
- `0.3.0-dev`: the same while 0.3.0 was being made, before files had a minor version,
  with a design and a textured-foil project.
- `0.3.0`: those files as this version saves them, format 2, a cut history, a cube
  downloaded for offline use (`offline/`) and the hardware checklist's results.

`tests/file_format.rs` opens each one and checks what's in it, checks that it reads the
same as before files had versions, saves it again and checks the older file is kept, and
checks that this version saves the `0.3.0-dev` files exactly as `0.3.0` has them, and the
cut history, the downloaded cube and the checklist's results as they are. A change
that breaks that last test is a change to the format: describe it here, and give it a new
version if an older version would misread it.
