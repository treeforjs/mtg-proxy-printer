# Changelog

Each release's downloads (a `.deb` and a tarball that installs without building) are on
the [releases page](https://github.com/treeforjs/mtg-proxy-printer/releases).

## 0.3.0 (not released yet)

### Designs of your own

- **New design** (on Home, or Ctrl+Shift+N) opens a canvas the size of the Cameo's
  mat, for shapes of your own rather than cards: squares, circles, triangles,
  pentagons, hexagons, octagons, stars, hearts and lines, from the rail on the left.
  Select, move, size and turn them with the mouse or in the inspector, with rulers,
  snapping to the grid and to other shapes, align and space evenly, front and back,
  groups, duplicate, flip, copy and paste between designs, and a Layers list to
  select, hide and lock shapes. The mat is 12 × 12 or 12 × 24 in, with the material
  on it sized as you like, measured in millimetres or inches. Designs save as
  `.mcdesign` files, with undo and crash recovery like any project.
- **Text** in any installed font, from the T on the rail: bold and italic, font
  size, letter and line spacing, lines lined up left, centre or right, and curved
  round a circle, up or down. It keeps the font's kerning and ligatures. Text can be
  turned into a shape for each letter, or into one shape that no longer needs the
  font.
- **Edit points**: double-click a shape, or **Edit points** in the inspector, to
  move the points its outline goes through and the handles that bend the curves
  either side of them. Click the outline to add a point, which splits a curve
  without changing it, and Delete or Backspace takes the selected points out. Make
  points corners or smooth, and the lines between them straight or curved, or drag a
  line to bend it. Split an outline open at a point, or a line in two, and join two
  ends to close a line or make two lines one. Any shape but a picture can be edited:
  it becomes an outline of its own where it was, warp and all, and text is turned
  into a shape first. Each drag is one step to undo.
- **Pen and freehand** tools, at the top of the rail, to draw shapes of your own on
  the mat. The pen puts down a point at each click, a corner, or a smooth point when
  you drag to pull out its curve; click the first point to close the shape, or press
  Enter or double-click to finish it as a line. Points snap as shapes do when
  they're moved. Freehand follows a drag and makes it a few smooth curves, keeping
  the corners where it turns sharply, and closes it when it ends where it started.
  The new shape is selected, in the design's next colour, as one step to undo.
- **Text along a path**: select a text and another shape, and **Put the text on the
  path** sets the text along the shape's outline, each letter turned to follow it,
  round a circle or a heart or along a wave drawn with the pen. Choose how far along
  it the text starts, or centre it there; whether the letters stand on the outline,
  have it through their middles or hang from it; and flip them to its other side.
  Letter spacing works as ever. The text keeps its own copy of the outline, so the
  shape can be hidden or deleted. Round a closed shape the text runs on past where the
  outline starts, and text longer than an open line is pointed out. **Take the text
  off the path** makes it straight again; Into letters, Into a shape and weld take the
  letters where they are along it.
- **Guides** dragged out of the rulers onto the mat, across it from the top ruler or
  down it from the left, showing where they are as you drag. Shapes, points and the
  pen snap to them. Drag one to move it, or back onto its ruler to take it away; show
  or hide them, lock them, or clear them all under Mat. They're saved with the design
  and never cut, printed or exported.
- **Make one for each line…**: select a design with text in it, paste or type a list
  (or load a text or CSV file), and get a copy for each line, the words filled in from
  it: a name on each place card, a label for each jar. With one text the line takes
  the place of its words; with several, the line's parts (split at tabs or commas)
  fill them in turn; and `{1}`, `{2}` or `{name}` in the words take a part by its
  place or by its heading in the list's first line. The copies go in rows on the
  material, each one grouped, as one step to undo. When they don't all fit, the box
  says how many do, and makes the roll longer or puts the rest on more mats (with a
  mat for each colour), or leaves the last lines out. Words that run past their shape
  are pointed out, or made smaller to fit.
- **Import SVG and DXF files** into a design, from the rail, by dropping them on
  the window, or by opening them with MagicCraft. SVGs keep their size, colours and
  place on the page, text included; DXFs keep their units and layers, and loose
  lines and arcs that meet are joined into whole outlines. `cut DRAWING.svg` (or
  `.dxf`) cuts one straight from the command line.
- **Import PDF, Illustrator and EPS files** the same ways. A PDF page's paths come in
  at their true size, where the page puts them, in their fill colours (or their
  lines'), through every move, turn and scale; pictures on it come in as pictures to
  print. A file of several pages opens a box showing each, to choose one. Illustrator
  files saved PDF-compatible (as they are unless that's unticked) read the same way.
  EPS files, and Illustrator files from before it saved PDFs, are read through
  Ghostscript when it's installed, and say so when it isn't. Text that isn't
  outlined is drawn into outlines by Ghostscript too, or left out with a note saying
  so. `cut DRAWING.pdf --page N` cuts a page from the command line.
- **Pictures**, PNG and JPG, come into a design the same ways, at the size their
  pixels per inch give them (smaller if they wouldn't fit on the material), and are
  kept inside the design file. Their background can be taken out, either the colour
  round the edges or one colour everywhere, with a tolerance, and brought back
  again. **Trace a cut outline** finds outlines round a picture's dark parts, a
  colour or its shape, with detail, smoothing and outer edge only, previewed in pink
  on the mat before the outline is made. Pictures print rather than cut; the Cut
  step shows them dashed.
- **Scan a drawing** on the printer's scanner (the scan button on the rail, or **Scan
  a drawing…** in the command palette) and it's traced into the design at its true
  size, worked out from the scan's pixels to the inch: a circle drawn 3 cm across cuts
  3 cm across. Scan at 150, 300 or 600 dpi; the glass round the drawing is cropped off,
  and the trace shows in pink over the scan as you choose how dark a line has to be
  (against the paper, so grey paper doesn't matter), every part or only the outside,
  the size of specks to leave out, and the smoothing. The scan can come too, as a
  picture to print and then cut round. **Open a scan…** takes one made another way.
- **Layers of vinyl, a colour each**, from a picture: its colours flattened to 2 to
  8, the background left out, the same every time, each traced into a layer of its
  own for a layered decal. Leave colours out, merge them or change their order (the
  colour covering most goes at the bottom to start with); stack the layers, each
  reaching an overlap under the ones above it, or lay them side by side. Specks too
  small to weed go to the colour round them. Each layer is previewed on the mat in
  its colour, then made as a shape in that colour, named after it and grouped with
  the picture, which is hidden; one more click turns on a mat for each colour and
  the marks to line up the layers.
- **Draw it with the pen**: a picture (a photo, say) made into lines for a pen to
  draw over it, at its size, more of them where it's darker. Hatching in 1 to 4
  directions, dots (stippling), one line drawn without lifting the pen, or a spiral
  that wiggles more where it's darker; with detail, the pen's width and how dark,
  shown on the mat as the pen will draw it, with about how long it takes. It's
  made as one shape drawn with a pen, and the picture is hidden.
- **A shape library** of a hundred shapes, from the shapes button on the rail or
  **Find a shape** in the command palette: basic shapes the rail hasn't room for
  (rounded rectangles, semicircles, arches, rings, crescents, crosses, teardrops),
  arrows, hearts, stars and bursts, badges and labels, banners and ribbons, speech
  bubbles, frames, flowers and leaves, and holiday shapes. Search by name or pick a
  category. Arrows, rings, frames, scalloped circles, flowers, cogs, banners and
  speech bubbles keep their settings, so their thickness, width, petals or teeth can
  still be changed in the inspector.
- **Templates**, from the box button on the rail or **Templates…** in the command
  palette: a tuck box or a box with a lid, made to the size inside; an envelope for a
  card of a given size, with a pointed, rounded or straight flap; a folded card,
  folding at the side or the top; gift tags, as many as you like in rows across the
  material, each with a hole for its string; and a cake topper of your own words,
  welded to a bar with stakes below. Each is cut round with its folds scored, grouped
  and placed in the middle of the material.
- **A deck box for a deck**, from **Make a deck box for this deck** in the command
  palette while a card project is open: a new design with a box sized for the
  project's cards, how many there are and the sleeves they're in (none, penny,
  standard or double-sleeved), with a little room to spare. It's a tuck box, or a box
  with a lid that the cards lie flat in, and **Deck box** under Templates makes one
  for any number of cards of any size.
- **A printed deck box**: turn on **Print the front** for a deck box under Templates
  and it prints, then cuts. The deck's name goes across the front in a bold face, as
  big as fits, with a card's art under it, taken from the art box of the card's
  picture or from the top of the card, title and all. The name can go on the spine or
  the top flap too, and the whole box prints in a colour you choose, past its outline
  by the bleed. It's still cut round its outline and its folds scored as before; fold
  it with the print outwards. It goes on the page the design prints, turned if that's
  how it fits. A tuck box too big for the page comes in two pieces, the front and the
  back with a glue tab of its own, and a box with a lid has its lid on a page of its
  own when they don't fit together. **Make a deck box for this deck** now prints the
  box with the deck's name and the first card's art, and offers the deck's cards to
  choose the art from.
- **Card dividers**, under Templates, or from **Make card dividers for this deck** in
  the command palette while a card project is open: one the size of a sleeved card for
  each label, with a tab on top, the tabs stepping across in three, four or five
  places so they don't hide each other. Labels are typed in a line each, or filled in
  by set or by colour, from the project's cards looked up on Scryfall (by set code
  when it can't be reached). A divider labelled with a colour prints in it. They
  print, then cut: each prints its face, tab and label and is cut round its outline,
  laid out inside the registration marks of a Letter or A4 page, page after page
  when they don't all fit.
- **Counters and tokens**, under Templates: round or rounded-square counters to punch
  out, as many of each as you like, of +1/+1, −1/−1, poison, life, loyalty, energy,
  experience, charge, shield, stun, oil and lore counters, and of Treasure, Food,
  Clue, Blood and Map tokens, the monarch, the initiative, the city's blessing and
  day and night, or words of your own. Each prints a plain colour with its name on it,
  as big as fits, and is cut round its edge, laid out in rows on the page like the
  dividers.
- **Jigsaw puzzles**, under Templates: as many pieces across and down as you like, with
  round tabs that go in or out and differ a little from each other in size, place and
  neck, as much as you choose; **Shuffle** makes another puzzle from the same settings.
  The pieces are cut as lines across and down and a border round them (with square or
  rounded corners), so no edge is cut twice, and the border is cut last. With a picture
  selected, or **Make a jigsaw…** in the picture's settings, the puzzle covers the
  picture, which prints, and the pieces are cut where it printed; without one, it's for
  card that's printed already, or plain.
- **QR codes and barcodes**, under Templates. A QR code of any text or link, with 7%,
  15%, 25% or 30% error correction and the size you choose; a Code 128 barcode of any
  text, or an EAN-13 of a 12- or 13-digit number (the check digit worked out, or
  checked), with its words under the bars if you like. Each prints, black on white,
  and is cut round the clear border a reader needs, as many as you like on a page;
  or it's cut from vinyl, the squares that touch joined into one outline, for you to
  weed. Squares under 3 mm, or bars under 1 mm, are pointed out as fiddly to weed.
- **Monograms**, under Templates: one to three initials in any font with letters to cut
  round. Three letters side by side, the middle one (the surname's) bigger; the letters
  in a circle, square, diamond or scalloped frame; or one big letter split across its
  middle by a band with a name or word in it, edged by bars that hold the halves
  together. Set the size, the space between the letters (less than 0 overlaps them),
  the frame's or bars' thickness and the gap inside them (less than 0 runs the letters
  or the word into them). It's welded into one piece, or kept as letters of their own;
  a piece that would come loose is pointed out.
- **Paper dice**, under Templates: a d4, d6, d8, d10, d12 or d20 laid flat as a net to
  cut out, fold and glue, sized by how tall it stands or by its edge. The net is worked
  out from the die itself, its folds scored and a glue tab on one of each pair of edges
  that meet, where it doesn't cover a face. The numbers print (and each die is cut out
  where it printed, as many as you like on a page), are drawn with the pen, or are left
  off. Opposite faces add up to one more than the sides; a d10 is numbered 0 to 9, its
  even numbers round one point, and a d4 at its corners, the roll being the number on top.
- **Cones and cylinders**, under Templates: a lampshade, a party hat, a cup sleeve
  (from the cup's measurements) or a cylinder, its side unrolled flat, the arcs as long as
  the circles round its top and bottom, joined with an overlap or a glue tab whose fold is
  scored. Too big for the material, it comes in as few pieces as fit, each with its own
  overlap or tab, to join in a ring.
- **Pop-up cards**, under Templates: a card that stands open at a right angle, with
  pop-ups cut and scored across its fold: boxes (parallel folds) and V-folds of the sizes
  you give, and the selected picture or shape standing on a box, the card cut round it
  above the box. Valley folds are scored and mountain folds cut in dashes, so they're told
  apart, and the section says which way each folds. Each pop-up is checked to fold flat
  inside the shut card, and a cover to glue it into can come with it.
- **Shadow boxes**, under Templates: the selected picture split by how dark it is into 2 to
  8 layers of card to stack in a box, each keeping the parts at its depth or nearer and
  joined to a frame round its edge, with a bridge wherever a part would fall out, and
  spacer frames between the layers, all sized to the box. The pieces are numbered from the
  back, the pen can write the numbers on, and each layer shows in the colour it is in the
  picture, to cut each from its own card.
- **Papercraft from a 3D model**, under Templates (or **Unfold a 3D model…**, or by
  opening or dropping the file): an OBJ or STL, text or binary, at the size you choose,
  its flat-lying triangles joined into faces and unfolded into pieces, a new piece
  wherever a face would overlap. Every cut edge has a glue tab on one side and the same
  number on both; folds are scored, with mountain and valley folds told apart; pieces
  are numbered. The pieces print in a colour of your own, laid out on page after page,
  then are cut; or the numbers and valley folds are drawn with a pen on plain card.
  Models of up to 600 faces.
- **Seam allowances for sewing**, under Seam allowance in the inspector: the selected
  shape is the sewing line, and the piece is cut exactly the allowance out from it (1/4
  in, 3/8 in, 5/8 in, 15 mm or your own), with the sewing line drawn with the pen if
  you like, V or slit notches in the middle of the sides and wherever a line drawn
  across the outline marks one, a grain line (lengthwise or bias), and a second piece
  mirrored beside it for "cut 2".
- **Quilt blocks**, under Templates: half-square triangle, flying geese, square in a
  square, log cabin, four-patch, nine-patch, hourglass, rail fence and pinwheel, at
  the size they come out sewn. Each piece is cut with the seam allowance round it, in
  the colour of its fabric, as many blocks as you like, the sewing lines drawn with
  the pen if you like.
- **Cotton fabric** in the materials, cut with the rotary blade.
- **A spin-down life counter**, under Templates: two discs, printed and then cut out,
  joined through their middles with a brad. The back disc has the numbers round its
  edge (1–20, 1–40 or a range of your own), evenly spaced; the front, a little smaller,
  has a window that shows one number at a time and a pointer to it. 0–99 takes two back
  discs, tens and units, under one front. Colours of your own, and a picture of your own
  on the front if you like; the numbers are as big as the window lets them be.
- **Pillow boxes**, under Templates: by their width, length and depth closed, two faces
  and a glue tab, each end closing on curved flaps folded in along scored arcs. The arcs
  are worked out from the size, so the two flaps at each end meet in the middle when
  it's folded.
- **Gable boxes**, under Templates: by their width, depth and height inside and how tall
  the handle stands, the roof sloping up to a handle with a hole through it to carry the
  box by, the ends closed by flaps that fold in under the roof, with a glue tab down the
  side and a bottom of glued flaps. The folds where the roof meets the handle fold the
  other way, and are a shape of their own.
- **Boxes with a hinged lid**, under Templates, in one piece: the lid joined to the back
  by a scored hinge, with a tuck flap at its front and dust flaps on the sides to fold
  in under it, and a glued bottom. The lid is two card thicknesses deeper than the box,
  so it closes over the walls.
- **Weld, unite, subtract, intersect, exclude and slice**, under Combine in the
  inspector. Weld joins overlapping shapes into one outline, with no cuts left where
  they overlapped. Unite joins them too, Subtract cuts the shapes on top out of the
  bottom one, Intersect keeps only where they all overlap and Exclude leaves that
  out; what these four make can be taken apart again with **Uncombine**. Slice cuts
  two overlapping shapes into their separate pieces, or a shape in two along a line
  drawn across it. Text works too, letters, holes and all, and each new shape keeps
  the colour that showed there.
- **Offset**, in the inspector: a new outline a set distance outside the selection,
  or inside it, with round or sharp corners. Overlapping or grouped shapes get one
  outline round them all, or one each if you'd rather. It goes behind the selection
  in a colour of its own: a border for a sticker or a shadow layer for a card.
- **Contour**, in the inspector: leave out any of the separate outlines a shape is
  drawn with, such as the hole in a letter or one piece of an imported drawing, by
  clicking it in a picture of the shape. What's left out isn't drawn or cut, and
  clicking it again, or Show all, brings it back.
- **Warp**, in the inspector: bend a shape into an arch (up or down), a bulge, a
  pinch, a wave, a flag or a rise, by as much as you like. The shape stays as it
  was underneath, so the bend can be changed or taken off at any time, and text
  stays text you can type in while it's warped.
- **Repeat**, in the inspector (or **Repeat the selection…** in the command palette):
  copies of the selection in a grid, so many rows and columns with the gap or the
  distance between them, and every other row moved across by half for bricks or a
  honeycomb; or round a circle, of a given radius or about the selection's own
  middle, all the way round or along an arc, each copy turned to face outward or
  keeping its turn. The copies show in pink on the mat until they're made, as shapes
  grouped with the selection, in one step to undo.
- **Symmetry**, for mandalas and snowflakes, from the snowflake on the rail (or S) and
  the Symmetry section of the inspector: 2 to 24 copies round a centre, each mirrored
  too if you like, as in a kaleidoscope (6 mirrored makes a snowflake). Faint lines out
  from the centre show the sectors while it's on; the centre starts in the middle of
  the material or of the selection, and can be dragged or typed in. What you draw with
  the pen or freehand shows every copy as you draw it, and a shape from the rail goes
  round the centre; the copies come with it in one step to undo. **Make symmetric
  copies of the selection** copies shapes already drawn round it, grouped with them or
  welded into one outline, in one step to undo, leaving out any copy that would lie on
  another. It's saved with the design.
- **Export the design**, from the rail or the command palette, as an SVG, DXF, PDF
  or PNG, the whole of it or only the selection. An SVG has each shape as a path in
  its colour at its real size, cut shapes as outlines, folds dashed, pen lines thin,
  printed shapes filled, text as outlines and pictures inside it; a DXF has the
  outlines as lines in millimetres, on a layer for each colour; a PDF is a page the
  size of the material with the design as it looks; a PNG is a picture of it at the
  resolution you choose, on a clear background. SVG, DXF and PDF files import back
  at the same size. On the command line: `export DESIGN.mcdesign OUT.svg|.dxf|.pdf|.png
  [--dpi N]`.
- **Cut the design** from its Cut step. The mat shows each cut in the order it's
  made, numbered, with the moves between them dashed. Cuts inside a shape go before
  the shape itself, so a piece never comes loose before its holes are cut; then the
  nearest cut is next, and lines are cut from their nearer end. A shape off the mat
  is caught before anything is sent, and one past the edge of the material is
  pointed out. On the command line: `cut DESIGN.mcdesign`.
- **Nesting** fits shapes close together on the material, to use as little of it
  as possible: the selection, or every shape. Shapes fit by their own outlines rather
  than their boxes, so a triangle nests against one turned round, and small shapes
  go inside the holes of big ones. Groups move as one, locked shapes stay put, and
  pieces keep the spacing you choose from each other and from the edges of the
  material. They may be turned in quarter or eighth turns, or not at all. Afterwards
  it says how much of the material the design takes.
- **Cut in tiles**, for a design bigger than the material: it's cut a tile the size
  of the material at a time, one job after another, loading the material for each.
  The tiles overlap by as much as you set, and show on the mat numbered. Shapes across
  a tile's edge are cut exactly at it. Tiles join by numbered crosses cut in the
  overlaps, or by glue tabs: a clean cut along the middle of the overlap on one tile
  and a tab on the other. On the command line: `cut DESIGN.mcdesign --tile N`.
- **Weeding** for vinyl, under Weeding in the Cut step: a box round the design, a
  margin out, and lines through the waste from the box to the design and between its
  pieces, no further apart than you set. The lines stop just short of every outline,
  so they never cut into the design. They're cut after the design, and the mat shows
  them with it before anything is cut.
- **Marks to line up layered vinyl**, under Layering in the Cut step, with a mat for
  each colour on: every colour is cut where it is in the design, with the same small
  squares or crosses cut outside it at three of its corners on every mat (or roll),
  as big and as far out as you set. Weed each layer leaving its marks, then stack the
  layers with transfer tape, the marks matched. The mats show the marks, a weeding
  box takes them in, and `cut DESIGN.mcdesign --mat N` cuts them with each mat.
- **Print, then cut** any design: turn on **Print** for a shape in the inspector
  and it prints in its colour, then cuts out where it printed. The design gets a
  Print step showing the page as it prints, with the registration marks and the
  space they need shaded; the material has to be Letter, A4 or Legal. Print it, or
  save it as a PDF, then the cut finds the marks first. On the command line:
  `pdf DESIGN.mcdesign OUT.pdf`, `print DESIGN.mcdesign`, then `cut DESIGN.mcdesign`.
- **Bleed for printed designs**: each printed shape prints a little past the line
  it's cut along, 1 mm unless you change it under **Bleed** in the Print step, so a
  cut a little off leaves no white edge. A colour or a pattern carries on past the
  outline, and a picture or a flattened piece has its edge carried out, as card
  images do; printed text has none. Where two pieces are closer than twice the bleed,
  each takes the half of the gap nearer it and neither prints on the other. On a
  sticker sheet it's the border that prints past its kiss cut. The bleed stays inside
  the registration marks, and the cuts stay where they are.
- **Printed designs over several pages**: a design that prints can have more than
  one page, side by side on the canvas, each a sheet on a mat of its own. Add a page
  under Mat or in the Print step, and move pieces onto it by dragging them across or
  with **Page** in the inspector. Dividers, counters and printed QR codes or barcodes
  that don't fit one page fill page after page, all added at once. Every page prints in one go, one job or one
  PDF, each with its own registration marks and only its own pieces. The Cut step
  cuts a page at a time: **Cut page 1**, then load the next printed page, and each
  page is ticked off when it's cut. A spoiled page prints again on its own from the
  Print step, with **Print again**, and is the page cut next. On the command line,
  `cut DESIGN.mcdesign --page N` cuts one page, and `pdf` or `print` with `--page N`
  makes just that page. A design saved before has one page and prints and cuts as it
  did.
- **Flatten** shapes into one printed piece: they print as they are, and only the
  outline round them all is cut, holes right through included. **Unflatten** puts
  them back as they were, wherever the piece has been moved or turned to.
- **Pattern fills** for printed shapes: stripes, dots, checks, plaid, zigzags or
  glitter over the shape's colour, or a picture of your own repeated. Set the
  pattern's colour, how often it repeats and its angle; the canvas shows it as it
  prints.
- **Mirror** a design across the material: in the Cut step for iron-on, which is cut
  from the back, and in the Print step for sublimation and transfer paper, which are
  pressed on face down. A printed design is cut mirrored with its print. A design
  with words in it, or named for a shirt or iron-on, gets a reminder in the Cut step.
- **Sticker sheets**: each printed shape gets a border, printed with it, and is
  kiss-cut round it with lighter settings, under **Kiss cut** in the Cut step and kept
  with the material as its blade settings are (sticker paper's own to start). Then
  the sheet can be cut out round them all with the Cut step's settings, or each
  sticker cut right out instead. **Fill the page** lays copies of a sticker out in
  rows, clear of the registration marks.
- **Score fold lines**: set a shape's **Action** in the inspector to **Score a
  fold**, and it's creased along its line instead of cut, shown dashed on the mat.
  Folds are scored first, with one light pass of the blade (its force and depth, or a
  scoring stylus's force and speed, are under Folds in the Cut step, kept with the
  material, so light and heavy card stock can each have their own), then the shapes
  are cut, each step set up on its own without unloading the mat.
- **Perforated and dashed cuts**: set a shape to **Perforate**, and it's cut in
  dashes with uncut bridges between them, perforated to tear along or dashed, with
  the lengths of each as you like. They're spread evenly round a shape, a line
  starts and ends with a cut, and the mat shows the very dashes the blade will cut.
- **Stencils**: select some shapes or text and choose **Add the bridges** under
  **Stencil** in the inspector (or **Stencil: add bridges** from the command
  palette), and every middle that would fall out of a stencil, as the middle of an O
  or an A would, is held on to the rest by bars left uncut. The bars are as wide as
  you like (1.5 mm to start with), one or two to each middle, at any angle (upright
  to start with), and a middle inside a middle is held on too. A picture shows the
  result before you add them; it's one step to undo, text becomes an outline, and
  shapes with no middles are left as they were.
- **Draw with pens, with single-line fonts**: set a shape to **Draw with a pen**,
  and it's drawn with a pen in the other tool holder before anything is scored or
  cut, the pen set up with its own force and speed (under Pen in the Cut step) and
  no blade offset. The Hershey fonts come with the app, in the font picker with the
  installed ones: Hershey Sans, Serif and Script, whose letters are single strokes
  for a pen rather than outlines, spaced, lined up and curved like any text.
- **Fills for pens**: a shape set to Draw with a pen can have its inside shaded with
  pen lines as well, under **Fill** in the inspector: how far apart the lines are
  (about the pen's width to start with), their angle, a second set across them to
  crosshatch, and whether the outline is drawn too. Holes and the middles of letters
  stay empty. The lines are drawn back and forth, one running on into the next along
  the outline where that's short, so the pen is lifted as little as it can be; they
  go with the outlines, before anything is cut, with the pen or the Heat Pen. The
  canvas shows them as they're drawn.
- **Both tool holders in one job, in the right order**: the blade in one holder and
  a pen or a scoring stylus in the other, chosen under **Tool holders** in the Cut
  step. The pen draws and the stylus scores first, each with its own force and
  speed, then the blade cuts, without unloading the mat. The Cut step, the toast on
  starting and `cut` on the command line say what to put in each holder. A cutter
  with one holder is stopped before it starts rather than cutting with the wrong
  tool.
- **The Kraft and rotary blades, the punch tool (rhinestone templates) and the
  Heat Pen**: choose them under Tool holders, each set up its own way (no blade
  offset for a point or the rotary blade, AutoBlade depth only for the AutoBlade)
  with its own force and speed. Before anything moves, the cutter is asked what's
  in each holder, and a job that finds the wrong tool there (a blade where the pen
  should be, say) stops. **Make a rhinestone template** turns shapes into holes for
  stones of the size you choose (SS6 to SS30), evenly along the outline or in rows
  across the inside, to cut or punch. The Heat Pen draws like a pen; its
  temperature is set on the pen, as the app says before starting.
- **Materials**: choose what you're cutting under Cut › Material, and the blade
  settings are filled in for it: which blade, its depth, force, speed and passes.
  The library has copy paper, card stock (light, 65–80 lb and heavy), textured,
  glitter, foil and laminated card stock, photo paper, vellum, kraft board,
  chipboard, thin cardboard, adhesive, iron-on and printable vinyl, sticker paper,
  washi sheets, bonded fabric and felt. Their settings are starting points, to try
  on a spare piece first: changes you make are kept with the material, and **Back
  to its starting settings** undoes them. Add materials of your own from the blade
  settings, name them and forget them. A design keeps its material, and each paper
  can be cut as one (**Cut as**, in the Print panel), so choosing textured card stock
  to print cards on also chooses its force and depth to cut them. On the command
  line: `materials`, and `--material` for `cut` and `test-cut`.
- **A mat for each colour**, turned on in the Cut step, for a design cut from
  several materials: each colour goes on a mat of its own, and every mat shows down
  the side. Pieces are packed from the top-left corner of the material a quarter
  inch apart, with holes and details kept in their shape. Drag a piece about its
  mat, or onto another mat or a mat of its own, and it stays where it's put; the
  layout saves with the design, and **Lay the mats out again** starts afresh. The
  mats are cut one at a time: after each, the app says which mat is next and what to
  load on it ("Load mat 2 of 3 with the red card stock"), and ticks off the mats
  cut. Each mat can have a material of its own. Lines drawn and folds scored stay
  with what they're on; a design printed first, or cut in tiles, stays on one mat.
  On the command line: `cut DESIGN.mcdesign --mat N`.
- **Attach** shapes, with a mat for each colour, to keep them where they are:
  they're cut on one mat together, exactly where they are on the canvas and to each
  other, whatever their colours, and the other pieces are arranged around them.
  Attach and Detach are on the bar under the selection, and Layers marks attached
  shapes with a link.
- **Cut from the roll**, with no mat: choose **Roll** under Mat, for material up to
  13 in wide and 3 m long, as much as a Cameo 5 feeds. The canvas is as long as the
  material, the Cut step shows how much of the roll the job uses, and the cutter
  feeds it out below the cut at the end, to be cut off there. With a mat for each
  colour on, each colour is a roll of its own; a design that prints is still cut on
  a mat.
- **Stock**: keep count of what's left of each material (under Cut › Stock) and
  paper (in the Print panel, under the paper), as sheets or as a roll with its length
  and width. Each real cut takes off a sheet for each mat or tile, or the length of
  roll it used with 10 mm either end to feed it in and cut it off; printing takes a
  sheet of the paper for each sheet or page. Dry runs, stopped cuts, test cuts and
  test prints take nothing. **I bought more** adds to what's left. The material says
  when it's running low (at 5 sheets or 500 mm, or as you set it), so does its name
  in the list, and Home lists everything running low; a cut or a print that needs
  more than there is says so before it starts. Kept with the settings, which are now
  format 1.1.
- **Cut history**: each real cut and print is kept once it ends, with the date and
  time, the project or design and its file, the mat, tile, page or sheet, the
  material or paper, each tool's holder, force, speed, depth and passes, how long it
  took, and whether it finished, was stopped or failed. Dry runs aren't kept. The Cut
  panel shows the project's last three cuts, Home the last three jobs, and **Cut
  history** (from either, or the command palette) all of them, newest first, or only
  the project's. Note how each went ("too shallow, try depth 8"), **Use these settings
  again** to put the blade and the material back as they were for it, **Open** its
  file at the Cut step, and **Export CSV…** for a spreadsheet. Saved as
  `history.json` in the data folder, the newest 1000 jobs.
- **The inspector stays inside the window**: nothing in it reaches past the window's
  right-hand edge any more, whatever's selected and whichever sections are open. The
  size lock sits right next to the height, the material list is narrower when it has
  two buttons beside it, and a few choices have shorter names, each saying more on
  hover: **Dark** to trace round, **Clipped** and **Rounded** gift tags, a **Framed**
  monogram, **Other** numbers on a life counter, and **Add one** and **Take one away**
  by a design's **Pages**.

### Speed

- **The Cut step of a busy design** keeps up: the order of the cuts, the mats for each
  colour and what the panel says about the job are worked out once after each change,
  not on every frame. A design of 2,000 shapes draws its Cut step in 8 ms rather than
  620.
- **A mat for each colour** is laid out four times as quickly, and once pieces have been
  moved by hand, the next layout, which starts from theirs, takes 8 ms for 2,000 shapes
  rather than 650. The Cut step showing those mats draws in 12 ms rather than 23, and in
  65 ms rather than 420 after a change.
- **The order of the cuts** is worked out ten times as quickly, each piece looked for
  among those near the blade rather than among all of them, in the same order as before:
  2 ms for 2,000 shapes rather than 24. Making their cut job takes 4 ms rather than 25,
  and the Cut step's first frame after a change 70 ms rather than 620.
- **Selecting and moving many shapes** is four times as quick: with all 2,000 shapes of a
  busy design selected, a frame takes 25 ms rather than 96, and dragging them 30 ms
  rather than 99.
- **The PDF of a big deck** is made seven times as quickly: card images are prepared for
  printing several at once. Twelve sheets of a 540-card cube take 0.2 s rather than 1.5
  the first time, and 19 ms rather than 57 once the images are prepared.
- **Scrolling a big deck** keeps up: thumbnails are made on up to four threads rather
  than two, and the Cards panel does less on each frame. Scrolled through a 540-card
  cube, its thumbnails are all there in 0.15 s rather than 0.27, and a frame takes 0.4 ms
  rather than 0.8.
- **A big collection** no longer fills the graphics memory: the Cards panel keeps the
  thumbnails of the 240 cards drawn last, and one scrolled past long ago loads again once
  it's back on screen. Scrolled through from end to end, a collection of 1,000 cards keeps
  240 thumbnails (216 MB) rather than all 1,000 (900 MB). Search previews are let go of the
  same way, those drawn least recently first rather than those found first.
- **After a fast scroll** the thumbnails of the rows on screen load first: rows scrolled
  past before theirs had started no longer hold them up, and load once they're back on
  screen, and search results the same. Scrolled quickly through a 540-card cube or a
  1,000-card collection, the thumbnails on screen are all there in 0.05 s rather than 0.15.

### Cards

- **Textured foil.** Lay foil over a printed sheet, and a stylus in the Cameo's
  second tool holder presses grooves into it, lined up with the print by the marks,
  before the sheet is cut without moving the mat. The grooves follow the shapes in
  each card's art, make a pattern (hammered, lines, crosshatch, waves, rings, rays or
  a swirl), or both, over the whole card, its gold, its art box or its frame.
  **Gleaming gold** hammers a card's gold and picks out its frame; **Textured foil**
  raises the art's shapes all over. The Cut view previews the grooves and how long
  they take, and keeps the stylus's force, speed and passes. On the command line:
  `texture PROJECT --sheet N`.
- **Ten foils, three ways to put them on**, each with its own steps in the Cut view.
  Over the print, a clear self-adhesive laminate: holographic, sparkle, shattered
  glass, gold or clear gloss. Printed on: metallic inkjet card stock, or holographic
  sticker paper stuck onto card stock. Under a clear sticker, pressed and cut from
  the mat's corner with **Cut the foil cards**: gold or silver mirror card, or
  holographic card. Each foil starts with its own stylus force, speed and passes,
  and keeps them as you set them; a laminate offers to cut the sheet as the new
  **Card stock, laminated** material, for that project only (the paper in the
  printer is still cut as it was for other projects, and the Cut step says which),
  and foil cards are cut as foil card stock.
  `texture --foil NAME` chooses one (the old `laminate`, `stock` and `sticker` still
  work), and `foils` lists them.
- **Wait after reading the marks**, under Cut › Cutter (`cut --pause` on the command
  line): once the cutter has found a sheet's marks, it goes back to the start and
  waits for **Continue**, so a sticky note over the card beside the bottom-left mark
  can come off before the cut. Designs that print (stickers, a deck box, dividers,
  counters) can wait the same way, in the app as on the command line, whose `--help`
  lists `--pause` for them. Troubleshooting explains why the note helps the cutter
  find the marks.
- **Cards for offline use.** **Offline** above the card list (or *Download cards for
  offline use* in the command palette, or Settings › Card images) downloads a set,
  found by its name or code, a Cube Cobra cube or the open project's cards ahead of
  time: their Scryfall data, the images of both faces and the tokens they make. It
  says first about how much they'll take, shows how far it's got with a **Stop**
  button, and lists what's downloaded, with each one's size and date, to **Update** or
  **Remove**. `magiccraft offline` does the same on the command line. When Scryfall
  can't be reached, a deck list, a downloaded cube's link, **Add tokens**, choosing a
  printing, search (by name, set and type, with the downloaded images) and card backs
  use what's downloaded and say so, and cards that aren't downloaded are named rather
  than stopping the import. Downloads are kept in
  `~/.local/share/magiccraft/offline/`, apart from the cache: deleting the cache
  leaves them, and a project whose images went with it gets them back when it opens.

### Cut

- A **Dry run** in the app no longer ticks anything off as done: not *Try a test
  cut* on Home, nor a sheet, mat, page or tile it went through. It says so when it's
  done instead, as `--dry-run` on the command line never ticked anything.
- **Test cut** works with the Kraft and rotary blades. It's cut with the tool the Cut
  step names in the blade's holder (the Kraft blade for chipboard, say), and when the
  cutter says another cutting blade is in that holder, with that one, at its own force
  and speed, saying so, rather than stopping because it isn't the blade. A pen there
  still stops it. `test-cut` on the command line does the same.
- The command line's `calibration-pdf`, `cut-calibration` and `calibrate` take
  `--project PROJECT`, to lay the calibration sheet out on that project's page with
  its paper and registration marks, as the app does with the open project. Without
  it, they use the usual marks, as before.
- **Test press**, under Textured foil, tries a foil and its stylus settings on a spare
  piece: a 30 mm square of the first card's texture, where it has the most grooves,
  pressed from the mat's corner with nothing printed, rather than a project with one
  card and a sheet for each try. On the command line, `texture PROJECT --test-press`.
- **Test kiss cut**, under Kiss cut in the Cut step, tries the kiss cut on a spare
  piece of sticker paper: a 25 mm square from the top-left corner, nothing printed, to
  peel off and check the backing is whole. On the command line, `test-cut --kiss`.
- The **Cameo 5 Alpha** and **Cameo 5 Alpha Plus** are recognised, on USB and over
  Bluetooth. On USB they have a vendor number of their own, so the udev rule has a line
  for it: install the rule again to use one on USB. Force still goes from 1 to 33, as on
  the other cutters: the higher force the Alphas take, up to 40, isn't offered yet.
- **Cut over Bluetooth.** A cutter paired in your system's Bluetooth settings is found
  and cut with as one on USB is: tests, sheets, designs, textures, from the app or the
  command line, with progress and **Stop** as on USB. The Cut step's Cutter section,
  the status bar, Home's setup checklist and `magiccraft devices` show *Bluetooth*
  beside its name. MagicCraft doesn't pair cutters: pair it first, and switch it on
  before a cut. It's connected when the cut starts and given back to your system when
  it ends. Bluetooth is slower than USB, so with a cutter on both the cut goes over USB,
  and the Cut step says so. With more than one cutter, **Cut with** under Cut › Cutter
  chooses the one to use, and it's remembered. When Bluetooth is off, the cutter isn't
  paired or can't be reached, or the connection drops part way, the app says which.
  The Flatpak is allowed Bluetooth for it, and the Arch and Debian packages suggest
  `bluez`.
- Nothing says to plug the cutter in by USB any more where Bluetooth would do: the
  setup checklist, the Cut step and the errors say to connect it either way.

### Setting up

- **Set up the cutter and printer** goes through the hardware checklist with you a step
  at a time, from **Getting set up** on Home, the Help window or the command palette,
  for the first runs on a Cameo 5 Alpha and an Epson ET-2980. Each step says what to do,
  with figures of it in the app's colours and words (the tools in each holder, loading
  the mat, the Bluetooth lamp, pairing in KDE's Bluetooth settings, the paper in the
  printer, the marks to measure, the scanner's glass), and buttons that do it with the
  app's own commands (make or open the test project and trial design, **Dry run**, the
  section of the panel it names, a test cut, look for the cutter or printer again) and
  command lines it runs and shows the answer of (`magiccraft devices`). It shows what
  the app sees now, what passing looks like, with **Passed**, **Failed** or **Skipped**,
  and boxes, *Yes / No* choices and tables for what to write down. Commands that need
  sudo are there to copy into a terminal, not run. What you tick and write is kept as
  you go, in `hardware-checklist.json`, and **Export…** saves the checklist filled in,
  as Markdown or JSON. The checklist itself stays one document,
  `docs/hardware-checklist.md`, which the app reads.

### Files

- Every file says which version of its format it's in, and the app checks it when
  it opens one. A project, design, settings, collection or crash copy saved by an
  older version opens as it always did, and the first time it's saved over, the file
  as it was is kept beside it (`Deck.format-1-backup.mtgproxy`) for that version to
  open. A project or design saved by a newer version isn't opened: the app says it
  was saved by a newer MagicCraft, and to update MagicCraft to open it. Settings
  saved by a newer version leave the app on its defaults, with a note saying so, and
  are kept the same way when it saves. A file from a newer version that only adds
  to the format opens, and what it added is kept when it's saved. Projects and
  designs are now format 2, which 0.2.0 and 0.1.0 refuse rather than opening a
  design as an empty card project.
- Saving can't leave half a file. Projects, designs, settings, the collection and
  crash copies are written to a new file beside the old one, flushed to the disk and
  only then put in its place, so a crash or a power cut while saving leaves the old
  file whole. A file reached through a symbolic link is saved where the link points.
- The file formats are written down in `docs/file-format.md`: each file's fields,
  their units and defaults, the versions, and how a file from an older version is
  brought up to date.

### Keyboard and screen readers

- **Everything from the keyboard.** Tab and Shift+Tab go through the buttons,
  fields and lists in order: the tabs and steps along the top, a design's rail, the
  sheet or the mat, the panel on the right, then the status bar. A ring in the
  appearance's focus colour shows which has the focus, and Enter or Space presses
  it. Escape closes any dialog and the command palette.
- **The sheet of cards** takes the focus too: the arrow keys then choose the cards
  on it, left and right through the sheet, up and down a row; Delete removes the
  chosen card.
- **A design's mat** takes the focus too: the arrow keys then nudge the selection
  (further with Shift) and Escape lets it go, rather than moving the focus on.
- **New keys**: V, P and F for the select, pen and freehand tools; 1 to 6 to add a
  square, circle, triangle, star, heart and line, and T for text, while a design is
  showing; Ctrl+I imports into a design and Ctrl+Shift+E exports it; Alt+1, Alt+2
  and Alt+3 go to the Cards (or Design), Print and Cut steps; Alt+Home goes Home;
  Ctrl+Page Down and Ctrl+Page Up (or Ctrl+Tab and Ctrl+Shift+Tab) go to the next
  and previous tab; Ctrl+= zooms in on the mat as Ctrl+Plus does. The tips on a
  design's rail give each button's key.
- Fixed: Ctrl+Shift+N made a new project rather than a new design, Ctrl+Shift+S
  ran Save rather than Save as, and Ctrl+Shift+Z undid rather than redid.
- Fixed: the keys stopped working once a button had been tabbed to. Now only typing
  in a field, or a dialog being open, holds them back.
- **Screen readers** can read the app: Orca reads every button, field, list row and
  tick box by its name, the buttons that only show an icon too. A field is read with
  the label beside it, and the sheet of cards, a design's mat and the mats to cut say
  what's on them and what's selected.
- **Text that reads in every appearance.** The focus ring stands out by at least 3 to
  1 from whatever it's drawn on, and the app's own text by at least 4.5 to 1, as WCAG
  AA asks. Fixed: the page and tile numbers on a design's mat were white on yellow in
  High contrast, and a card's "Image missing" was orange on grey in Light.
- **Text size**: Ctrl+Alt+Plus and Ctrl+Alt+Minus make the text, and everything with
  it, larger and smaller, and Ctrl+Alt+0 puts it back; Ctrl+Plus, Ctrl+Minus and
  Ctrl+0 do the same wherever no design's mat is showing. It's under Settings ›
  Appearance too, and kept for next time. With large text in a small window the
  search field at the top narrows, then makes way (Ctrl+K still opens the palette),
  and a design's rail scrolls, so nothing runs into anything else.
- Tabbing to a button out of sight in the panel on the right, on Home or on a
  design's rail scrolls it into view.
- **Keyboard shortcuts** lists every key, in groups: press F1, Ctrl+/ or Shift+?, find
  it in the command palette, or use its button on Home. The README has the same list.

### Updates

- **Signed releases.** Each download on the releases page, `SHA256SUMS` included, has
  a signature beside it (the same name with `.minisig` on the end), made with the
  project's release key, and the app checks it before it installs an update: an
  update without its signature, one that doesn't match it, or one signed as another
  version or file (an older release's, say) isn't saved or installed, and the app says
  which. The checksum is still checked too. The README says how to check a download by
  hand with `minisign`; the public key is in `packaging/magiccraft-release.pub`.
  0.2.0 and older don't check signatures, so they update to this version by its
  checksum only.

## 0.2.0 (2026-12-13)

### Cards

- Double-faced cards print on both sides: the back face behind its front, on the
  back of the sheet, instead of as a card of its own. On for new projects, under
  Sheet in the Print panel. Their backs print even with card backs turned off.
  Reprinting one, or removing it, takes both faces.
- When the last sheet has empty spots, the Cards panel offers to fill them: with the
  tokens the cards make, the cards waiting in Reprints (moved off it), or copies of
  the selected card. They go after every other card, so nothing already placed moves.
- Import your collection from a CSV export (ManaBox, Moxfield, Deckbox and the
  like) or a card list, and **Skip cards I own** leaves out the copies you have when
  adding a deck. On the command line: `collection` and `import --skip-owned`.
- **Make a card** draws a playtest card: name, mana cost, type, rules and flavor
  text, power/toughness and your own art in a plain frame, with a preview as you
  type. The pencil on its row changes it. On the command line: `make-card`.
- **Low-ink copy** makes a copy of a project with each card drawn as its text from
  Scryfall, black on white with no art, for about a twentieth of the ink: to
  playtest a deck before printing it in colour. Two-sided cards keep both faces,
  back to back, and split and adventure cards show every half. On the command line:
  `low-ink`.
- A project made from a deck link or a list file remembers it, and **Check for
  changes** in the Cards panel lists the cards added to the deck and cut from it
  since. Print just the new cards, as a project of their own, and bring the project
  up to date. On the command line: `update`.
- Choose the printing a list's cards get when it doesn't name one: Scryfall's
  choice, the oldest or the newest, and regular frames only (no showcase,
  borderless, extended or full art). **Printing** in the Add cards dialog, or
  `import --prefer oldest|newest --regular-frame`.
- Cards whose images are under 200 dpi at card size, and so may print blurry, are
  marked in the Cards panel with their dpi, and `pdf` and `print` warn about them.
- The Cards panel's **Tokens** button is now **Add tokens**.

### Print

- A Sheets section in the Print and Cut panels ticks off each sheet as its front and
  back print and as it's cut, and saves the ticks with the project, so a long run can
  pick up where it left off. Click a box to change it.
- Print a run of sheets, such as 9 to 15 after a jam, with **Print sheets** from and
  to, or `--sheets 9-15` on the command line (for `print` and `pdf`). **The rest**
  fills in the sheets still to do.
- Paper type lists the types the printer itself offers, read from CUPS: Epson's own
  paper types (which include the print quality) with its ESC/P-R driver, or the
  printer's IPP types when it's driverless. A paper set to a type the printer doesn't
  offer stops the print with a message, instead of CUPS quietly printing on the
  default settings.
- Ink levels in the Print panel, with a warning when an ink is low, and the printer's
  problems (out of paper, jammed, stopped).
- Sheets always ask for colour, so a queue set to greyscale can't turn the cards grey.
- The Print panel warns when the printer margin is narrower than the printer can
  print, so registration marks would be cut off, and offers the printer's own margin.
  A driverless printer that says it has another paper size loaded gets a warning too.
- What printing a project costs, in the Print panel's Cost section: from each paper's
  price a sheet, and an ink estimate from the price and page yield of a set of ink
  and how much of each card image is coloured in.
- An optional proxy mark, under Sheet: a small *PROXY* label at the bottom of every
  card, on its front or on its back. It's saved with the project.
- A back alignment test lines the card backs up with their fronts: print its front,
  turn the sheet over, print its back, and read where each cross on the front lands
  on the grid behind it. **Apply readings** sets the nudge, and warns when the paper
  went in at an angle. On the command line: `back-test-pdf` and `align-backs`.
- `magiccraft devices` shows each printer's paper types, quality levels, ink, margin,
  loaded paper and problems; `magiccraft papers --type` lists the printer's paper types and sets one.
- The messages about missing CUPS and SANE tools name the package for each
  distribution.
- A long printer or paper name no longer makes the Print panel wider than the window.

### App

- Combine open projects into a new one, to print several decks in one run: a card
  in more than one is there once with its copies added up. The app opens every
  project given on its command line.
- A setup checklist on Home walks through the one-time steps: finding the printer
  and the cutter, a test cut, calibrating the cutter, lining up the backs and
  checking the colour. Each step ticks itself off when it's done, and the list can
  be hidden.
- Unsaved changes survive a crash or a power cut: the app keeps a copy of each
  project with unsaved changes, and opens them again at the next start.
- Check for updates: the app looks for a new version each time it starts (and when
  you ask, in the command palette or Settings), shows what's new, and when you click
  **Download and install**, downloads it, checks it against the release's checksums
  and installs it the way you installed this copy: over itself for `install.sh`,
  with flatpak for the Flatpak, and with apt or pacman for the packages, which ask
  for your password. Then **Restart now** opens the new version with your projects.
  `magiccraft upgrade` does the same on the command line. Turn off the look at
  start in Settings.

### Install

- A PKGBUILD for Arch Linux, in `packaging/arch`, builds a release into a pacman
  package, and one in `packaging/arch-bin` installs the release's prebuilt program
  without compiling anything. Each release has that package ready-made too,
  `magiccraft-bin-<version>-1-x86_64.pkg.tar.zst`.
- A Flatpak with each release, `magiccraft-<version>-x86_64.flatpak`. It prints and
  scans with the system's CUPS and SANE.

## 0.1.0 (2026-12-12)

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
