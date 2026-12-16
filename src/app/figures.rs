//! The figures in the hardware checklist's steps: what a step asks you to do with the
//! cutter, the printer and the paper, drawn here so they follow the appearance and are
//! labelled with the app's own words. `<!-- figure: NAME ARGS -->` in the checklist puts
//! one in a step.
//!
//! They're schematic. Where they show the machines, they follow the makers' manuals: the
//! Cameo 5 Alpha's (CAMEO5A-UM-151: the holders, the Guiding Line, the pinch roller marks,
//! the buttons and the Bluetooth lamp) and the ET-2980's User's Guide (CPD-64024: the rear
//! paper feeder, the edge guides, the output tray, the ink tanks, the scanner's corner
//! mark, the 3 mm margins). What those don't show, such as what the holders and tools look
//! like or the grid on the mat, is drawn as plain boxes and lines. KDE Plasma's Bluetooth
//! settings have Plasma 6's words (Pair Device…, Enabled, Connect) on a plain window.
//!
//! Paper, mats, ink and cuts are content, drawn the same in every appearance, as the
//! canvas draws them; the machines, labels and arrows take the appearance's colours.

use egui::accesskit::Role;
use egui::text::LayoutJob;
use egui::{Align, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, vec2};

use craft_ui::Tokens;
use craft_ui::tokens::{radius, space, type_size};

/// A point or a size, in the figure's own units: 1 is a point on screen at full size.
type P = [f32; 2];

const PAPER: Color32 = Color32::from_rgb(0xFC, 0xFC, 0xFA);
const PAPER_EDGE: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x94);
const INK: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
const MAT: Color32 = Color32::from_rgb(0xDC, 0xE2, 0xE7);
const MAT_EDGE: Color32 = Color32::from_rgb(0xA9, 0xB3, 0xBC);
const GRID: Color32 = Color32::from_rgb(0xC0, 0xC9, 0xD1);
/// A cut, as the design previews draw one.
const CUT: Color32 = Color32::from_rgb(0xE0, 0x3E, 0x8C);
/// A sketch pen's line.
const PEN: Color32 = Color32::from_rgb(0x2B, 0x4F, 0xB0);
/// A scored fold.
const FOLD: Color32 = Color32::from_rgb(0x1F, 0x8A, 0xC0);
const RED: Color32 = Color32::from_rgb(0xD6, 0x45, 0x3D);
const TEAL: Color32 = Color32::from_rgb(0x2E, 0x9E, 0x8F);
const GOLD: Color32 = Color32::from_rgb(0xC9, 0xA1, 0x3B);
/// The back of a real card.
const CARD_BACK: Color32 = Color32::from_rgb(0x7A, 0x55, 0x30);
/// The Bluetooth lamp: flashing blue, and dark blue (the Alpha's manual, p. 21).
const LAMP_BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
const LAMP_DARK: Color32 = Color32::from_rgb(0x1E, 0x3A, 0x8A);
/// The ET-2980's inks, left to right in its tank unit.
const INKS: [(&str, &str, Color32); 4] = [
    ("BK", "Black", Color32::from_rgb(0x1A, 0x1A, 0x1A)),
    ("C", "Cyan", Color32::from_rgb(0x00, 0xA3, 0xE0)),
    ("M", "Magenta", Color32::from_rgb(0xD6, 0x00, 0x7E)),
    ("Y", "Yellow", Color32::from_rgb(0xF2, 0xC5, 0x00)),
];

/// What can be in a tool holder, by the word a figure uses for it: what's written under
/// it, and what the title calls it.
const TOOLS: &[(&str, &str, &str)] = &[
    ("autoblade", "AutoBlade", "the AutoBlade"),
    ("empty", "Empty", ""),
    ("pen", "Sketch pen, in a pen holder", "a sketch pen"),
    ("stylus", "Scoring stylus", "the scoring stylus"),
    ("heat-pen", "Heat Pen", "the Heat Pen"),
    ("kraft", "Kraft blade, its depth set by hand", "the Kraft blade"),
];

/// What a scanner figure shows on the glass.
const ON_GLASS: &[&str] = &["blank", "chart", "cards"];

type Paint = fn(&Fig, &[String]);

/// What a measurement is drawn on: the figure's background, the paper, or the paper with its
/// words off it.
#[derive(Clone, Copy)]
enum On {
    Figure,
    Paper,
    Edge,
}

/// A figure ready to draw: its title (its name for a screen reader too), the words under
/// it, its size at full size, and what draws it.
pub struct Drawing {
    pub title: String,
    pub caption: String,
    size: P,
    paint: Paint,
}

/// The figure a marker names, or why there's none.
pub fn find(name: &str, args: &[String]) -> Result<Drawing, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let d = |title: &str, caption: &str, size: P, paint: Paint| Ok(Drawing { title: title.to_owned(), caption: caption.to_owned(), size, paint });
    match (name, words.as_slice()) {
        ("quarter-sheet", []) => d(
            "A quarter sheet",
            "Cut a Letter sheet in four: a quarter, 4¼ × 5½ in (108 × 140 mm), is enough for a test cut, which goes 10 mm in from its corner.",
            [560.0, 236.0],
            quarter_sheet,
        ),
        ("holders", [one, two]) => {
            let (a, b) = (tool(one)?, tool(two)?);
            let title = match (a.2.is_empty(), b.2.is_empty()) {
                (true, true) => "Both tool holders empty".to_owned(),
                (false, true) => format!("{} in tool holder 1, holder 2 empty", capital(a.2)),
                (true, false) => format!("Tool holder 1 empty, {} in holder 2", b.2),
                (false, false) => format!("{} in tool holder 1, {} in holder 2", capital(a.2), b.2),
            };
            let extra = match *two {
                "pen" => {
                    " The sketch pen adapter in the box fits holder 1 only, its manual says, so a pen beside the AutoBlade needs a pen holder made for holder 2."
                }
                "stylus" => " Holder 2 takes a scoring stylus, an embossing tool, or an empty pen in a pen holder: whichever you have.",
                "heat-pen" => " Set the Heat Pen's temperature as its instructions say, and let it heat up: the app can't set it.",
                "kraft" => " Set the Kraft blade's depth by hand before it goes in: 6 for 1 mm chipboard.",
                _ if *one == "empty" => " For an air run nothing is in either holder: the head moves, and nothing touches the paper.",
                _ => "",
            };
            Ok(Drawing {
                title,
                caption: format!(
                    "Seen from the front: tool holder 1 on the left, holder 2 on the right. To change a tool, pull the holder's lock lever toward you, push the tool all the way in, and lock the lever again.{extra} The tools are drawn as plain shapes."
                ),
                size: [560.0, 262.0],
                paint: holders,
            })
        }
        ("keep-results", []) => d(
            "Keeping what each step turns up",
            "Photograph each result beside a rule, keep the pieces in an envelope marked with the step's number, and keep the files in ~/hardware-runs.",
            [600.0, 210.0],
            keep_results,
        ),
        ("holder-stages", []) => d(
            "What's in each holder through Phase 1",
            "The AutoBlade stays in holder 1 throughout. Holder 2 changes as few times as it can: empty, then the pen, then the stylus, which stays for Phase 3. The dashed ones are optional.",
            [620.0, 176.0],
            holder_stages,
        ),
        ("bluetooth", []) => d(
            "The Bluetooth button and its lamp",
            "Switch Bluetooth on with the cutter's Bluetooth button. Its lamp is white when Bluetooth is off, flashes blue when the cutter can be connected to, and lights dark blue while it's connected (the Alpha's manual).",
            [490.0, 250.0],
            bluetooth,
        ),
        ("bluetooth-pair", []) => d(
            "Pairing in KDE's Bluetooth settings",
            "KDE Plasma's System Settings, on its Bluetooth page, with the words it uses; the rest is drawn plainly. The line under the cutter's name says what kind of device it is, which the cutter decides.",
            [660.0, 252.0],
            bluetooth_pair,
        ),
        ("bluetooth-found", []) => d(
            "How MagicCraft shows the paired cutter",
            "Home, Cut › Cutter and the status bar, with the app's own words. On USB, the status bar says Cameo 5 Alpha connected instead.",
            [660.0, 214.0],
            bluetooth_found,
        ),
        ("mat-corner", []) => d(
            "A quarter sheet in the mat's top-left corner",
            "The sheet's top and left edges run along the edges of the mat's grid. Cuts without registration marks are measured from this corner, and the top edge goes into the cutter first. The grid is drawn plainly: the one on your mat may differ.",
            [560.0, 262.0],
            mat_corner,
        ),
        ("load-mat", []) => d(
            "Loading the mat",
            "Seen from above, with the front of the cutter at the bottom. The mat's left edge on the Guiding Line, the right pinch roller at the 12-inch mat's mark, the mat pushed straight in against the rollers, then Media Load. The marks, rollers and buttons are where the Alpha's manual draws them, not to scale.",
            [640.0, 290.0],
            load_mat,
        ),
        ("test-card", []) => d(
            "The test card",
            "A card 63 × 88 mm with round corners, 10 mm in from the paper's left and top edges: the 63 mm side across the mat, the 88 mm side down it.",
            [560.0, 250.0],
            test_card,
        ),
        ("whole-mat", []) => d(
            "The square and the circle on a Letter sheet",
            "The square is 190 × 250 mm, 10 mm in from the paper's left and top edges, so both diagonals are 314.0 mm. The circle inside is cut first, then the square round it.",
            [560.0, 316.0],
            whole_mat,
        ),
        ("blade-depth", []) => d(
            "How deep the blade goes",
            "Depth is how far the blade sticks out: the AutoBlade sets it itself, from Depth under Cut › Blade. Force is how hard it presses. Aim for the middle one: through the card, with the mat only lightly scored.",
            [600.0, 214.0],
            blade_depth,
        ),
        ("cut-result", []) => d(
            "Reading a cut",
            "A clean cut drops out all round. The others say what to change under Cut › Blade, one setting at a time.",
            [600.0, 214.0],
            cut_result,
        ),
        ("kiss-cut", []) => d(
            "A kiss cut, and a cut right through",
            "A kiss cut goes through the vinyl or the sticker paper's face and leaves the backing whole, so the shape peels off. A cut right through takes the backing too.",
            [600.0, 200.0],
            kiss_cut,
        ),
        ("iron-on", []) => d(
            "Iron-on, cut mirrored",
            "The iron-on goes on the mat shiny side down, and is cut mirrored. The weeding box and lines let the waste come away in strips. Pressed onto fabric, the words read the right way.",
            [620.0, 226.0],
            iron_on,
        ),
        ("fold-lines", []) => d(
            "A fold and two perforations",
            "Three lines across a card: the fold is scored first, then the perforations and the outline are cut.",
            [560.0, 200.0],
            fold_lines,
        ),
        ("mats-by-colour", []) => d(
            "A mat for each colour",
            "Each colour is cut on a mat of its own, packed from the corner. Attached shapes are cut where they are on the canvas instead.",
            [640.0, 214.0],
            mats_by_colour,
        ),
        ("tiles", []) => d(
            "A circle cut in tiles",
            "A 180 mm circle on 100 × 130 mm tiles, each overlapping the next by 10 mm. Lay them over one another with the numbered crosses matched.",
            [560.0, 248.0],
            tiles,
        ),
        ("roll", []) => d(
            "Cutting from the roll",
            "With no mat, the material comes off the roll straight into the cutter, its left edge on the Guiding Line. When the cut ends, the cutter feeds it out to just below the cut. The Roll Feeder is drawn plainly.",
            [600.0, 262.0],
            roll,
        ),
        ("long-mat", []) => {
            d("The 12 × 24 in mat", "The long mat beside the 12 × 12 in one, with the 50 mm square 540 mm down it.", [560.0, 286.0], long_mat)
        }
        ("pen-gap", []) => d(
            "The drawn square inside the cut one",
            "The pen draws a 50 mm square and the blade cuts a 54 mm one round it, so the gap is 2 mm on every side. Gaps that differ by side mean the two holders don't line up with each other.",
            [560.0, 238.0],
            pen_gap,
        ),
        ("stages", []) => d(
            "One job, three stages",
            "A folded card with words on its front: the pen draws, the fold is scored, then the outline is cut, without unloading between.",
            [640.0, 196.0],
            stages,
        ),
        ("foil-layers", []) => d(
            "Foil under a clear sticker",
            "The stylus presses the card's texture into the mirror card, then the foil cards are cut without moving the mat. In 3.11 the card printed on clear sticker paper goes on top.",
            [620.0, 226.0],
            foil_layers,
        ),
        ("printer-setup", []) => d(
            "Setting up the printer",
            "The printer on the same Wi-Fi as the computer, or by USB at its back; a queue for it in your system's printer settings, driverless or with Epson's driver; then Home ticks Set up the printer. The printer is drawn plainly.",
            [640.0, 192.0],
            printer_setup,
        ),
        ("paper-path", []) => d(
            "Loading paper in the ET-2980",
            "Paper goes in the rear paper feeder, printable side up and short edge first, in the middle, with the edge guides against it but not too tight, and no higher than the arrow mark on the guides. It comes out on the front output tray. The printer is drawn plainly.",
            [620.0, 236.0],
            paper_path,
        ),
        ("marks-ruler", []) => d(
            "Measuring the registration marks",
            "The square at the top left and the brackets at the top right and bottom left, each 8 mm in from the paper's edges. On Letter, the marks span 199.9 mm across and 263.4 mm down, outer edge to outer edge.",
            [560.0, 300.0],
            marks_ruler,
        ),
        ("margins", []) => d(
            "The printer margin and the inset",
            "The printer can't print the 3 mm nearest each edge (the ET-2980's guide says 3.0 mm). The marks sit 8 mm in, so each prints whole. Printers often need more room at the bottom.",
            [560.0, 268.0],
            margins,
        ),
        ("ink-tanks", []) => d(
            "The ink tanks and the levels in the app",
            "The ET-2980's tanks are at its front right, black, cyan, magenta and yellow from left to right. Compare each with its bar in the Printer section. The printer is drawn plainly, and the levels are only an example.",
            [620.0, 220.0],
            ink_tanks,
        ),
        ("paper-sizes", []) => d(
            "Letter and A4",
            "A4 is narrower than Letter and longer. With one loaded and the sheets set to the other, the Printer section says so.",
            [600.0, 270.0],
            paper_sizes,
        ),
        ("colour-test", []) => d(
            "The colour test",
            "The selected card nine ways, each labelled: lighter to the right, more saturated further down. Card 2 is how cards print now.",
            [600.0, 292.0],
            colour_test,
        ),
        ("turn-paper", []) => d(
            "Turn paper",
            "Side to side turns the sheet over like a book's page, so its top stays at the top. Top to bottom turns it like a notepad's, so its top goes to the bottom.",
            [640.0, 210.0],
            turn_paper,
        ),
        ("back-grid", []) => d(
            "Reading a cross on its grid",
            "Against a light, read where the middle of each cross lands on the grid behind it: right and down are positive, and each small square is 0.5 mm. This one reads right 1.0, down 0.5.",
            [600.0, 262.0],
            back_grid,
        ),
        ("scanner", [what]) if ON_GLASS.contains(what) => {
            let (title, extra) = match *what {
                "blank" => ("A blank sheet on the scanner", "A blank sheet of the card stock over the whole glass."),
                "chart" => ("The colour chart on the scanner", "The chart printed side down, against the corner."),
                _ => ("The cards on the scanner", "The reference card and your real cards face down, a little apart."),
            };
            Ok(Drawing {
                title: title.to_owned(),
                caption: format!(
                    "Seen from above, with the front of the printer at the bottom and the document cover open behind. {extra} Close the cover before you scan. The arrow marks the corner, at the front right of the glass, as the ET-2980's guide draws it; the rest is drawn plainly."
                ),
                size: [600.0, 262.0],
                paint: scanner,
            })
        }
        _ if args.is_empty() => Err(format!("there's no figure called {name}")),
        _ => Err(format!("there's no figure {name} {}", args.join(" "))),
    }
}

/// The tool a holders figure names.
fn tool(word: &str) -> Result<&'static (&'static str, &'static str, &'static str), String> {
    TOOLS.iter().find(|t| t.0 == word).ok_or_else(|| format!("a tool holder can't have {word} in it"))
}

fn capital(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Draw the figure a marker names, its words under it. A name the app doesn't know draws
/// nothing (the checklist's tests make sure there are none).
pub fn show(ui: &mut Ui, name: &str, args: &[String], t: &Tokens) {
    let Ok(d) = find(name, args) else { return };
    let s = (ui.available_width() / d.size[0]).min(1.15);
    let (rect, resp) = ui.allocate_exact_size(vec2(d.size[0], d.size[1]) * s, Sense::hover());
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_role(Role::Image);
        node.set_label(format!("Figure: {}", d.title));
    });
    if ui.is_rect_visible(rect) {
        let p = ui.painter_at(rect);
        p.rect(rect, radius::LG, t.field, Stroke::new(1.0, t.border), StrokeKind::Inside);
        (d.paint)(&Fig { p, o: rect.min, s, t: *t }, args);
    }
    ui.add_space(space::XS);
    let mut job = LayoutJob::default();
    let format = |font_id: FontId, color: Color32| egui::TextFormat { font_id, color, ..Default::default() };
    job.append(&format!("{}. ", d.title), 0.0, format(craft_ui::fonts::semibold(ui.ctx(), type_size::SMALL), t.text));
    job.append(&d.caption, 0.0, format(craft_ui::fonts::regular(type_size::SMALL), t.text_muted));
    ui.allocate_ui_with_layout(vec2(rect.width(), 0.0), egui::Layout::top_down(Align::Min), |ui| ui.add(egui::Label::new(job).wrap()));
    ui.add_space(space::MD);
}

/// Where a figure draws: its corner and scale, and the appearance's colours.
struct Fig {
    p: egui::Painter,
    o: Pos2,
    s: f32,
    t: Tokens,
}

impl Fig {
    fn at(&self, [x, y]: P) -> Pos2 {
        self.o + vec2(x, y) * self.s
    }

    fn rect(&self, xy: P, [w, h]: P) -> Rect {
        Rect::from_min_size(self.at(xy), vec2(w, h) * self.s)
    }

    fn stroke(&self, width: f32, colour: Color32) -> Stroke {
        Stroke::new((width * self.s).max(0.6), colour)
    }

    fn font(&self, size: f32, bold: bool) -> FontId {
        let px = (size * self.s).max(8.0);
        if bold { craft_ui::fonts::semibold(self.p.ctx(), px) } else { craft_ui::fonts::regular(px) }
    }

    /// The same figure, drawing only inside a part of it.
    fn within(&self, xy: P, wh: P) -> Fig {
        Fig { p: self.p.with_clip_rect(self.rect(xy, wh).intersect(self.p.clip_rect())), o: self.o, s: self.s, t: self.t }
    }

    fn fill(&self, xy: P, wh: P, round: f32, fill: Color32, stroke: Stroke) -> Rect {
        let r = self.rect(xy, wh);
        self.p.rect(r, round * self.s, fill, stroke, StrokeKind::Inside);
        r
    }

    /// A part of a machine.
    fn body(&self, xy: P, wh: P, round: f32) -> Rect {
        self.fill(xy, wh, round, self.t.hover, self.stroke(1.5, self.t.icon))
    }

    /// A smaller part on a machine, such as a button or a tool.
    fn part(&self, xy: P, wh: P, round: f32) -> Rect {
        self.fill(xy, wh, round, self.t.surface_raised, self.stroke(1.0, self.t.icon))
    }

    fn paper(&self, xy: P, wh: P) -> Rect {
        self.fill(xy, wh, 0.0, PAPER, self.stroke(1.0, PAPER_EDGE))
    }

    /// A cutting mat, with a grid every `step` inside a border of `border`.
    fn mat(&self, xy: P, [w, h]: P, border: f32, step: f32) {
        self.fill(xy, [w, h], 5.0, MAT, self.stroke(1.0, MAT_EDGE));
        let [x, y] = [xy[0] + border, xy[1] + border];
        let [gw, gh] = [w - 2.0 * border, h - 2.0 * border];
        let mut k = 1.0;
        while k * step < gw - 0.5 {
            self.line(&[[x + k * step, y], [x + k * step, y + gh]], 0.6, GRID);
            k += 1.0;
        }
        k = 1.0;
        while k * step < gh - 0.5 {
            self.line(&[[x, y + k * step], [x + gw, y + k * step]], 0.6, GRID);
            k += 1.0;
        }
        self.fill([x, y], [gw, gh], 0.0, Color32::TRANSPARENT, self.stroke(1.2, MAT_EDGE));
    }

    fn line(&self, pts: &[P], width: f32, colour: Color32) {
        self.p.add(Shape::line(pts.iter().map(|q| self.at(*q)).collect(), self.stroke(width, colour)));
    }

    fn polygon(&self, pts: &[P], fill: Color32) {
        self.p.add(Shape::convex_polygon(pts.iter().map(|q| self.at(*q)).collect(), fill, Stroke::NONE));
    }

    fn dashed(&self, pts: &[P], width: f32, colour: Color32, dash: f32, gap: f32) {
        let pts: Vec<Pos2> = pts.iter().map(|q| self.at(*q)).collect();
        self.p.extend(Shape::dashed_line(&pts, self.stroke(width, colour), dash * self.s, gap * self.s));
    }

    fn dashed_rect(&self, [x, y]: P, [w, h]: P, width: f32, colour: Color32, dash: f32, gap: f32) {
        self.dashed(&[[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]], width, colour, dash, gap);
    }

    fn circle(&self, c: P, r: f32, fill: Color32, stroke: Stroke) {
        self.p.circle(self.at(c), r * self.s, fill, stroke);
    }

    /// An arc round `c`, from angle `a0` to `a1` (radians, clockwise from three o'clock).
    fn arc(&self, c: P, r: f32, a0: f32, a1: f32, width: f32, colour: Color32) -> Vec<P> {
        let n = 24;
        let pts: Vec<P> = (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            })
            .collect();
        self.line(&pts, width, colour);
        pts
    }

    /// An arrowhead at `tip`, pointing away from `from`.
    fn head(&self, from: P, tip: P, colour: Color32) {
        let (a, b) = (self.at(from), self.at(tip));
        let d = (b - a).normalized();
        let n = vec2(-d.y, d.x);
        let size = 7.0 * self.s.max(0.7);
        let base = b - d * size;
        self.p.add(Shape::convex_polygon(vec![b, base + n * size * 0.5, base - n * size * 0.5], colour, Stroke::NONE));
    }

    /// A line through `pts` with a head at the end.
    fn arrow(&self, pts: &[P], width: f32, colour: Color32) {
        let (Some(tip), Some(before)) = (pts.last(), pts.len().checked_sub(2).and_then(|i| pts.get(i))) else { return };
        let (a, b) = (self.at(*before), self.at(*tip));
        let back = (b - a).normalized() * 6.0 * self.s.max(0.7);
        let mut line: Vec<Pos2> = pts.iter().map(|q| self.at(*q)).collect();
        if let Some(last) = line.last_mut() {
            *last = b - back;
        }
        self.p.add(Shape::line(line, self.stroke(width, colour)));
        self.head(*before, *tip, colour);
    }

    /// A measurement between two points: a line with a head or a tick at each end, and its
    /// words at `words`, in colours that show on what they're drawn on.
    fn dim(&self, a: P, b: P, text: &str, words: P, anchor: Align2, on: On) {
        let (c, ink) = match on {
            On::Figure => (self.t.text_muted, self.t.text),
            On::Paper => (INK.gamma_multiply(0.6), INK),
            On::Edge => (INK.gamma_multiply(0.6), self.t.text),
        };
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        self.line(&[a, b], 1.0, c);
        if len > 24.0 {
            self.head(b, a, c);
            self.head(a, b, c);
        } else {
            let (dx, dy) = ((b[0] - a[0]) / len.max(0.01), (b[1] - a[1]) / len.max(0.01));
            for e in [a, b] {
                self.line(&[[e[0] - dy * 4.0, e[1] + dx * 4.0], [e[0] + dy * 4.0, e[1] - dx * 4.0]], 1.0, c);
            }
        }
        self.text(words, anchor, text, type_size::CAPTION, ink, false);
    }

    fn text(&self, at: P, anchor: Align2, text: &str, size: f32, colour: Color32, bold: bool) -> Rect {
        self.p.text(self.at(at), anchor, text, self.font(size, bold), colour)
    }

    /// A label in the figure.
    fn label(&self, at: P, anchor: Align2, text: &str) -> Rect {
        self.text(at, anchor, text, type_size::SMALL, self.t.text, false)
    }

    /// Words that wrap at `width`, their lines lined up as `anchor` says.
    fn words(&self, at: P, anchor: Align2, width: f32, text: &str, colour: Color32) -> Rect {
        let mut job = LayoutJob::simple(text.to_owned(), self.font(type_size::SMALL, false), colour, width * self.s);
        job.halign = anchor.x();
        let galley = self.p.layout_job(job);
        let r = anchor.anchor_size(self.at(at), galley.size());
        let pos = match anchor.x() {
            Align::Min => r.left_top(),
            Align::Center => r.center_top(),
            Align::Max => r.right_top(),
        };
        self.p.galley(pos, galley, colour);
        r
    }

    /// A line from something in the figure to its label.
    fn callout(&self, from: P, to: P, anchor: Align2, width: f32, text: &str) {
        self.line(&[from, to], 1.0, self.t.text_muted);
        self.circle(from, 2.0, self.t.text_muted, Stroke::NONE);
        let gap = match anchor.x() {
            Align::Min => 4.0,
            Align::Center => 0.0,
            Align::Max => -4.0,
        };
        self.words([to[0] + gap, to[1]], anchor, width, text, self.t.text);
    }

    /// A number in a circle, for an order.
    fn badge(&self, c: P, text: &str) {
        self.circle(c, 9.0, self.t.accent, Stroke::NONE);
        self.text(c, Align2::CENTER_CENTER, text, type_size::CAPTION, self.t.text_on_accent, true);
    }

    /// A card's outline: 63 × 88 with round corners, at any size.
    fn card(&self, xy: P, wh: P, colour: Color32, width: f32) {
        let r = wh[0] * 3.0 / 63.0;
        self.fill(xy, wh, r, Color32::TRANSPARENT, self.stroke(width, colour));
    }

    /// A tick, for what passes.
    fn tick(&self, c: P) {
        self.line(&[[c[0] - 5.0, c[1]], [c[0] - 1.5, c[1] + 4.0], [c[0] + 6.0, c[1] - 5.0]], 2.0, self.t.success);
    }
}

fn quarter_sheet(f: &Fig, _: &[String]) {
    // Letter at 16 to the inch, cut in four.
    let (x, y, w, h) = (40.0, 24.0, 136.0, 176.0);
    f.paper([x, y], [w, h]);
    f.fill([x, y], [w / 2.0, h / 2.0], 0.0, f.t.accent.gamma_multiply(0.18), f.stroke(1.5, f.t.accent));
    f.dashed(&[[x + w / 2.0, y], [x + w / 2.0, y + h]], 1.0, INK, 4.0, 3.0);
    f.dashed(&[[x, y + h / 2.0], [x + w, y + h / 2.0]], 1.0, INK, 4.0, 3.0);
    f.label([x + w / 2.0, y + h + 8.0], Align2::CENTER_TOP, "Letter, 8½ × 11 in");
    f.arrow(&[[x + w / 2.0 + 10.0, y + 30.0], [262.0, y + 30.0]], 1.5, f.t.accent);
    // The quarter at 32 to the inch: 1.26 to the millimetre.
    let (qx, qw, qh, mm) = (272.0, 136.0, 176.0, 32.0 / 25.4);
    f.paper([qx, y], [qw, qh]);
    f.card([qx + 10.0 * mm, y + 10.0 * mm], [63.0 * mm, 88.0 * mm], CUT, 1.5);
    f.label([qx + qw / 2.0, y + qh + 8.0], Align2::CENTER_TOP, "A quarter, 4¼ × 5½ in");
    f.callout([qx + 73.0 * mm, y + 40.0], [qx + qw + 16.0, y + 40.0], Align2::LEFT_TOP, 120.0, "A test card, 10 mm in from the corner");
}

fn holders(f: &Fig, args: &[String]) {
    let t = &f.t;
    f.text([24.0, 14.0], Align2::LEFT_TOP, "Seen from the front", type_size::CAPTION, t.text_muted, false);
    // The rail, and the carriage on it.
    f.body([24.0, 62.0], [512.0, 10.0], 3.0);
    f.body([140.0, 40.0], [280.0, 124.0], 10.0);
    for (k, cx) in [215.0_f32, 345.0].into_iter().enumerate() {
        let word = args.get(k).map_or("empty", String::as_str);
        let changed = !matches!(word, "autoblade" | "empty");
        f.text([cx, 34.0], Align2::CENTER_BOTTOM, &format!("Tool holder {}", k + 1), type_size::SMALL, t.text, true);
        f.fill([cx - 34.0, 56.0], [68.0, 92.0], 6.0, t.pressed, f.stroke(1.0, t.icon));
        draw_tool(f, cx, word);
        let name = TOOLS.iter().find(|x| x.0 == word).map_or("", |x| x.1);
        let colour = if changed { t.accent_text } else { t.text };
        f.words([cx, 218.0], Align2::CENTER_TOP, 124.0, name, colour);
        if changed {
            f.fill([cx - 40.0, 50.0], [80.0, 160.0], 8.0, Color32::TRANSPARENT, f.stroke(2.0, t.accent));
        }
    }
    // The mat under the tools.
    f.fill([24.0, 204.0], [512.0, 7.0], 2.0, MAT, f.stroke(1.0, MAT_EDGE));
}

/// A tool in a holder, centred on `cx`, its tip just above the mat.
fn draw_tool(f: &Fig, cx: f32, word: &str) {
    let t = &f.t;
    let cone = |w: f32, tip: f32| {
        f.polygon(&[[cx - w, 176.0], [cx + w, 176.0], [cx + 3.0, tip], [cx - 3.0, tip]], t.icon);
    };
    match word {
        "empty" => {
            f.dashed_rect([cx - 15.0, 64.0], [30.0, 112.0], 1.0, t.text_faint, 4.0, 3.0);
        }
        "autoblade" => {
            f.part([cx - 15.0, 64.0], [30.0, 112.0], 6.0);
            cone(15.0, 196.0);
            f.line(&[[cx, 196.0], [cx, 202.0]], 1.5, t.icon);
            // The AutoBlade is marked with a 1, for holder 1.
            f.text([cx, 110.0], Align2::CENTER_CENTER, "1", type_size::BODY, t.text, true);
        }
        "pen" => {
            f.part([cx - 18.0, 70.0], [36.0, 100.0], 4.0);
            f.fill([cx - 10.0, 52.0], [20.0, 128.0], 4.0, PEN.gamma_multiply(0.35), f.stroke(1.0, t.icon));
            f.polygon(&[[cx - 10.0, 180.0], [cx + 10.0, 180.0], [cx + 2.0, 198.0], [cx - 2.0, 198.0]], PEN);
            f.line(&[[cx, 198.0], [cx, 203.0]], 2.0, PEN);
        }
        "stylus" => {
            f.part([cx - 12.0, 64.0], [24.0, 112.0], 6.0);
            f.fill([cx - 3.0, 176.0], [6.0, 20.0], 1.0, t.icon, Stroke::NONE);
            f.circle([cx, 199.0], 4.0, t.icon, Stroke::NONE);
        }
        "heat-pen" => {
            f.part([cx - 15.0, 64.0], [30.0, 112.0], 6.0);
            cone(12.0, 198.0);
            f.line(&[[cx + 15.0, 92.0], [cx + 50.0, 104.0], [cx + 110.0, 112.0], [cx + 180.0, 106.0]], 2.0, t.icon);
            for k in [-1.0_f32, 1.0] {
                let x = cx + k * 20.0;
                f.line(&[[x, 196.0], [x - 3.0, 190.0], [x + 3.0, 184.0], [x, 178.0]], 1.5, t.warning);
            }
        }
        _ => {
            // The Kraft blade, with the collar its depth is set by.
            f.part([cx - 15.0, 64.0], [30.0, 112.0], 6.0);
            f.fill([cx - 17.0, 146.0], [34.0, 16.0], 3.0, t.surface_raised, f.stroke(1.0, t.icon));
            f.line(&[[cx, 146.0], [cx, 154.0]], 1.5, t.danger);
            cone(13.0, 198.0);
            f.line(&[[cx, 198.0], [cx, 203.0]], 1.5, t.icon);
        }
    }
}

fn keep_results(f: &Fig, _: &[String]) {
    let t = &f.t;
    // A photo of a result beside a rule.
    f.fill([24.0, 24.0], [170.0, 120.0], 6.0, t.surface_raised, f.stroke(1.0, t.icon));
    f.paper([40.0, 40.0], [100.0, 88.0]);
    f.card([56.0, 50.0], [50.0, 70.0], CUT, 1.5);
    f.fill([150.0, 36.0], [24.0, 96.0], 2.0, Color32::from_rgb(0xE8, 0xD9, 0x9A), f.stroke(1.0, PAPER_EDGE));
    for k in 0..20 {
        let y = 40.0 + k as f32 * 4.6;
        let w = if k % 5 == 0 { 10.0 } else { 5.0 };
        f.line(&[[150.0, y], [150.0 + w, y]], 0.8, INK);
    }
    f.words([109.0, 156.0], Align2::CENTER_TOP, 180.0, "A photo of each result beside a rule", t.text);
    // An envelope marked with the step.
    let (ex, ey) = (232.0, 44.0);
    f.paper([ex, ey], [140.0, 92.0]);
    f.line(&[[ex, ey], [ex + 70.0, ey + 50.0], [ex + 140.0, ey]], 1.0, PAPER_EDGE);
    f.text([ex + 70.0, ey + 72.0], Align2::CENTER_CENTER, "1.5", type_size::TITLE, INK, true);
    f.words([ex + 70.0, 156.0], Align2::CENTER_TOP, 160.0, "The pieces in an envelope marked with the step", t.text);
    // The files.
    let (fx, fy) = (410.0, 30.0);
    f.fill([fx, fy], [60.0, 14.0], 3.0, t.accent_soft, f.stroke(1.0, t.icon));
    f.fill([fx, fy + 10.0], [168.0, 104.0], 4.0, t.accent_soft, f.stroke(1.0, t.icon));
    for (k, name) in ["settings-before.json", "materials-before.txt", "foils-before.txt", "test-cut.svg"].iter().enumerate() {
        f.text([fx + 12.0, fy + 26.0 + k as f32 * 20.0], Align2::LEFT_CENTER, name, type_size::CAPTION, t.text, false);
    }
    f.words([fx + 84.0, 156.0], Align2::CENTER_TOP, 170.0, "The files in ~/hardware-runs", t.text);
}

fn holder_stages(f: &Fig, _: &[String]) {
    let t = &f.t;
    let cols: [(&str, f32, f32); 6] = [
        ("1.1–1.12", 100.0, 130.0),
        ("1.13–1.14", 230.0, 90.0),
        ("1.15", 320.0, 76.0),
        ("1.16", 396.0, 70.0),
        ("1.17", 466.0, 70.0),
        ("After", 536.0, 70.0),
    ];
    for (name, x, w) in cols {
        f.text([x + w / 2.0, 18.0], Align2::CENTER_CENTER, name, type_size::CAPTION, t.text_muted, false);
        f.line(&[[x, 30.0], [x, 150.0]], 1.0, t.divider);
    }
    f.text([16.0, 64.0], Align2::LEFT_CENTER, "Holder 1", type_size::SMALL, t.text, true);
    f.text([16.0, 118.0], Align2::LEFT_CENTER, "Holder 2", type_size::SMALL, t.text, true);
    let chip = |x: f32, y: f32, w: f32, text: &str, optional: bool, now: bool| {
        let fill = if now { t.accent_soft } else { t.surface_raised };
        f.fill([x + 4.0, y], [w - 8.0, 30.0], 6.0, fill, if optional { Stroke::NONE } else { f.stroke(1.0, t.icon) });
        if optional {
            f.dashed_rect([x + 4.0, y], [w - 8.0, 30.0], 1.0, t.icon, 4.0, 3.0);
        }
        f.words([x + w / 2.0, y + 15.0], Align2::CENTER_CENTER, w - 14.0, text, t.text);
    };
    chip(100.0, 49.0, 506.0, "AutoBlade, throughout", false, false);
    chip(100.0, 103.0, 130.0, "Empty", false, false);
    chip(230.0, 103.0, 90.0, "Sketch pen", false, true);
    chip(320.0, 103.0, 76.0, "Stylus", false, true);
    chip(396.0, 103.0, 70.0, "Heat Pen", true, false);
    chip(466.0, 103.0, 70.0, "Kraft, rotary", true, false);
    chip(536.0, 103.0, 70.0, "Stylus", false, true);
    f.text([100.0, 158.0], Align2::LEFT_TOP, "A step's tool change is at its start.", type_size::CAPTION, t.text_muted, false);
}

fn bluetooth(f: &Fig, _: &[String]) {
    let t = &f.t;
    // The buttons, as the Alpha's manual draws them.
    f.body([30.0, 24.0], [190.0, 196.0], 14.0);
    let button = |c: P| f.circle(c, 15.0, t.surface_raised, f.stroke(1.0, t.icon));
    let ic = t.icon;
    // Repeat Job.
    button([75.0, 62.0]);
    let pts = f.arc([75.0, 62.0], 7.0, -1.2, 4.0, 1.5, ic);
    if let (Some(a), Some(b)) = (pts.get(pts.len() - 2), pts.last()) {
        f.head(*a, [b[0] + (b[0] - a[0]) * 2.0, b[1] + (b[1] - a[1]) * 2.0], ic);
    }
    // Bluetooth, lit.
    let bt = [175.0, 62.0];
    f.circle(bt, 20.0, Color32::TRANSPARENT, f.stroke(3.0, LAMP_BLUE));
    button(bt);
    rune(f, bt, 1.0, ic);
    // The position keys round Pause.
    let mid = [125.0, 128.0];
    for (dx, dy) in [(0.0_f32, -1.0_f32), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
        let c = [mid[0] + dx * 30.0, mid[1] + dy * 30.0];
        f.circle(c, 12.0, t.surface_raised, f.stroke(1.0, t.icon));
        let (nx, ny) = (-dy, dx);
        f.polygon(
            &[
                [c[0] + dx * 5.0, c[1] + dy * 5.0],
                [c[0] - dx * 3.0 + nx * 5.0, c[1] - dy * 3.0 + ny * 5.0],
                [c[0] - dx * 3.0 - nx * 5.0, c[1] - dy * 3.0 - ny * 5.0],
            ],
            ic,
        );
    }
    button(mid);
    f.fill([mid[0] - 5.0, mid[1] - 6.0], [3.5, 12.0], 1.0, ic, Stroke::NONE);
    f.fill([mid[0] + 1.5, mid[1] - 6.0], [3.5, 12.0], 1.0, ic, Stroke::NONE);
    // Media Removal and Media Load.
    for (c, up) in [([75.0, 192.0], false), ([175.0, 192.0], true)] {
        button(c);
        let s = if up { -1.0 } else { 1.0 };
        f.line(&[[c[0] - 6.0, c[1] - 3.0 * s], [c[0], c[1] + 3.0 * s], [c[0] + 6.0, c[1] - 3.0 * s]], 2.0, ic);
    }
    f.text([125.0, 232.0], Align2::CENTER_TOP, "The Alpha's buttons", type_size::CAPTION, t.text_muted, false);
    f.callout([196.0, 50.0], [252.0, 28.0], Align2::LEFT_CENTER, 120.0, "Bluetooth");
    // The lamp.
    let rows: [(Color32, &str, bool); 3] = [
        (Color32::WHITE, "White: Bluetooth off", false),
        (LAMP_BLUE, "Flashing blue: ready to connect", true),
        (LAMP_DARK, "Dark blue: connected", false),
    ];
    for (k, (colour, words, flashing)) in rows.iter().enumerate() {
        let y = 76.0 + k as f32 * 40.0;
        if *flashing {
            for a in [0.0_f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI, 3.0 * std::f32::consts::FRAC_PI_2] {
                f.arc([262.0, y], 14.0, a + 0.35, a + 1.2, 1.5, LAMP_BLUE);
            }
        }
        f.circle([262.0, y], 9.0, *colour, f.stroke(1.0, t.icon));
        f.label([282.0, y], Align2::LEFT_CENTER, words);
    }
}

/// Bluetooth's mark, `k` times the size it is on the cutter's button.
fn rune(f: &Fig, c: P, k: f32, colour: Color32) {
    let r = |x: f32, y: f32| [c[0] + x * k, c[1] + y * k];
    f.line(&[r(-5.0, -4.0), r(5.0, 4.0), r(0.0, 8.5), r(0.0, -8.5), r(5.0, -4.0), r(-5.0, 4.0)], 1.5, colour);
}

/// The app's circle-check: a step done, or a cutter found.
fn circle_check(f: &Fig, c: P, colour: Color32) {
    f.circle(c, 7.5, Color32::TRANSPARENT, f.stroke(1.5, colour));
    f.line(&[[c[0] - 3.5, c[1]], [c[0] - 1.0, c[1] + 2.5], [c[0] + 3.5, c[1] - 2.5]], 1.5, colour);
}

/// A button in a window, with its words.
fn window_button(f: &Fig, xy: P, wh: P, words: &str) {
    let t = &f.t;
    f.fill(xy, wh, 4.0, t.hover, f.stroke(1.0, t.border));
    f.text([xy[0] + wh[0] / 2.0, xy[1] + wh[1] / 2.0], Align2::CENTER_CENTER, words, type_size::CAPTION, t.text, false);
}

fn bluetooth_pair(f: &Fig, _: &[String]) {
    let t = &f.t;
    // System Settings, on its Bluetooth page.
    let (wx, wy, ww, wh) = (20.0, 24.0, 420.0, 200.0);
    f.fill([wx, wy], [ww, wh], 6.0, t.surface_raised, f.stroke(1.0, t.icon));
    f.fill([wx, wy], [ww, 24.0], 6.0, t.hover, Stroke::NONE);
    f.line(&[[wx, wy + 24.0], [wx + ww, wy + 24.0]], 1.0, t.divider);
    f.text([wx + ww / 2.0, wy + 12.0], Align2::CENTER_CENTER, "System Settings", type_size::CAPTION, t.text, true);
    // Its pages down the side, drawn plainly but for Bluetooth.
    let side = 112.0;
    f.line(&[[wx + side, wy + 24.0], [wx + side, wy + wh]], 1.0, t.divider);
    for k in 0..6 {
        let y = wy + 44.0 + k as f32 * 26.0;
        if k == 2 {
            f.fill([wx + 6.0, y - 11.0], [side - 12.0, 22.0], 4.0, t.accent_soft, Stroke::NONE);
            f.text([wx + 14.0, y], Align2::LEFT_CENTER, "Bluetooth", type_size::CAPTION, t.accent_text, true);
        } else {
            f.fill([wx + 14.0, y - 3.0], [side - 44.0 - (k % 3) as f32 * 10.0, 6.0], 3.0, t.divider, Stroke::NONE);
        }
    }
    // The page's title, Pair Device… and the switch for Bluetooth.
    let (px, pw) = (wx + side, ww - side);
    f.text([px + 12.0, wy + 44.0], Align2::LEFT_CENTER, "Bluetooth", type_size::SMALL, t.text, true);
    let (bx, by) = (px + 124.0, wy + 33.0);
    f.fill([bx, by], [92.0, 22.0], 4.0, t.hover, f.stroke(1.0, t.border));
    f.text([bx + 24.0, by + 11.0], Align2::LEFT_CENTER, "Pair Device…", type_size::CAPTION, t.text, false);
    f.line(&[[bx + 10.0, by + 11.0], [bx + 18.0, by + 11.0]], 1.2, t.text);
    f.line(&[[bx + 14.0, by + 7.0], [bx + 14.0, by + 15.0]], 1.2, t.text);
    f.text([px + pw - 40.0, wy + 44.0], Align2::RIGHT_CENTER, "Enabled", type_size::CAPTION, t.text, false);
    f.fill([px + pw - 34.0, wy + 37.0], [24.0, 14.0], 7.0, t.accent, Stroke::NONE);
    f.circle([px + pw - 17.0, wy + 44.0], 5.0, t.text_on_accent, Stroke::NONE);
    f.badge([bx - 12.0, wy + 44.0], "1");
    // The cutter, once it's paired.
    let ry = wy + 66.0;
    f.fill([px + 6.0, ry], [pw - 12.0, 44.0], 4.0, t.hover, Stroke::NONE);
    f.circle([px + 28.0, ry + 22.0], 12.0, t.surface_raised, f.stroke(1.0, t.icon));
    rune(f, [px + 28.0, ry + 22.0], 0.8, t.icon);
    f.text([px + 48.0, ry + 15.0], Align2::LEFT_CENTER, "CAMEO 5 ALPHA-…", type_size::CAPTION, t.text, true);
    f.fill([px + 48.0, ry + 27.0], [56.0, 6.0], 3.0, t.divider, Stroke::NONE);
    window_button(f, [px + pw - 72.0, ry + 11.0], [60.0, 22.0], "Connect");
    f.badge([px + pw - 92.0, ry + 22.0], "2");
    f.text([wx + ww / 2.0, wy + wh + 8.0], Align2::CENTER_TOP, "System Settings › Bluetooth, in KDE Plasma", type_size::CAPTION, t.text_muted, false);
    // What to do, by the numbers.
    let tx = 470.0;
    f.badge([tx + 9.0, 58.0], "1");
    f.words(
        [tx + 24.0, 50.0],
        Align2::LEFT_TOP,
        162.0,
        "Switch the cutter's Bluetooth on, so its lamp flashes blue. Then Pair Device…, and choose CAMEO 5 ALPHA-… in the list it shows.",
        t.text,
    );
    f.badge([tx + 9.0, 150.0], "2");
    f.words(
        [tx + 24.0, 142.0],
        Align2::LEFT_TOP,
        162.0,
        "Paired: it's listed here from now on. MagicCraft connects to it itself when a cut starts.",
        t.text,
    );
}

fn bluetooth_found(f: &Fig, _: &[String]) {
    let t = &f.t;
    let panel = |xy: P, wh: P, title: &str| {
        f.text([xy[0], xy[1] - 6.0], Align2::LEFT_BOTTOM, title, type_size::CAPTION, t.text_muted, false);
        f.fill(xy, wh, 6.0, t.surface, f.stroke(1.0, t.border));
    };
    // Home's Getting set up, with the step done.
    panel([20.0, 34.0], [272.0, 60.0], "Home › Getting set up");
    circle_check(f, [42.0, 54.0], t.success);
    f.text([58.0, 54.0], Align2::LEFT_CENTER, "Connect the cutter", type_size::BODY, t.text_muted, false);
    f.text([58.0, 74.0], Align2::LEFT_CENTER, "Found the Cameo 5 Alpha (Bluetooth).", type_size::SMALL, t.text_muted, false);
    // Cut › Cutter.
    panel([308.0, 34.0], [332.0, 88.0], "Cut › Cutter");
    f.text([322.0, 52.0], Align2::LEFT_CENTER, "Cutter", type_size::SMALL, t.text, true);
    circle_check(f, [328.0, 76.0], t.success);
    let found = f.words([342.0, 68.0], Align2::LEFT_TOP, 290.0, "Cameo 5 Alpha (Bluetooth: CAMEO 5 ALPHA-…)", t.text);
    let below = (found.bottom() - f.o.y) / f.s + 6.0;
    f.words([342.0, below], Align2::LEFT_TOP, 290.0, "Paired. It connects when a cut starts, so switch it on first.", t.text_muted);
    // The status bar, along the bottom of the window.
    f.text([20.0, 166.0], Align2::LEFT_BOTTOM, "The status bar, at the bottom of the window", type_size::CAPTION, t.text_muted, false);
    f.fill([20.0, 172.0], [620.0, 28.0], 0.0, t.surface, f.stroke(1.0, t.border));
    for (x, w) in [(32.0, 44.0), (88.0, 52.0), (152.0, 60.0)] {
        f.fill([x, 183.0], [w, 6.0], 3.0, t.divider, Stroke::NONE);
    }
    let words = f.text([628.0, 186.0], Align2::RIGHT_CENTER, "Cameo 5 Alpha (Bluetooth)", type_size::SMALL, t.text_muted, false);
    let left = (words.left() - f.o.x) / f.s;
    f.fill([left - 6.0, 176.0], [628.0 - left + 10.0, 20.0], 4.0, Color32::TRANSPARENT, f.stroke(1.5, t.accent));
}

fn mat_corner(f: &Fig, _: &[String]) {
    let t = &f.t;
    let (mx, my, size, border) = (40.0, 44.0, 210.0, 12.0);
    let step = (size - 2.0 * border) / 12.0;
    f.mat([mx, my], [size, size], border, step);
    let (gx, gy) = (mx + border, my + border);
    f.paper([gx, gy], [4.25 * step, 5.5 * step]);
    f.fill([gx, gy], [4.25 * step, 5.5 * step], 0.0, Color32::TRANSPARENT, f.stroke(1.5, t.accent));
    f.arrow(&[[mx + size / 2.0, my - 4.0], [mx + size / 2.0, my - 26.0]], 1.5, t.accent);
    f.label([mx + size / 2.0 + 10.0, my - 22.0], Align2::LEFT_CENTER, "Top edge: goes in first");
    // The corner, closer.
    let (zx, zy, zw, zh) = (320.0, 44.0, 210.0, 172.0);
    f.dashed(&[[gx + 4.25 * step, gy], [zx, zy]], 1.0, t.text_faint, 3.0, 3.0);
    f.dashed(&[[gx + 4.25 * step, gy + 2.0 * step], [zx, zy + zh]], 1.0, t.text_faint, 3.0, 3.0);
    let z = f.within([zx, zy], [zw, zh]);
    z.fill([zx, zy], [zw, zh], 0.0, MAT, Stroke::NONE);
    let (cx, cy, k) = (zx + 40.0, zy + 40.0, 52.0);
    for i in 1..5 {
        let d = i as f32 * k;
        z.line(&[[cx + d, cy], [cx + d, zy + zh]], 0.8, GRID);
        z.line(&[[cx, cy + d], [zx + zw, cy + d]], 0.8, GRID);
    }
    z.paper([cx, cy], [zw, zh]);
    z.line(&[[cx, zy + zh], [cx, cy], [zx + zw, cy]], 2.0, MAT_EDGE);
    z.line(&[[cx, zy + zh], [cx, cy], [zx + zw, cy]], 1.0, t.accent);
    f.fill([zx, zy], [zw, zh], 4.0, Color32::TRANSPARENT, f.stroke(1.0, t.icon));
    f.words([cx + 12.0, cy + 18.0], Align2::LEFT_TOP, 150.0, "Its top and left edges on the grid's edges", INK);
    f.text([zx + zw / 2.0, zy + zh + 8.0], Align2::CENTER_TOP, "The corner, closer", type_size::CAPTION, t.text_muted, false);
}

fn load_mat(f: &Fig, _: &[String]) {
    let t = &f.t;
    // The cutter from above, its front at the bottom.
    f.body([20.0, 40.0], [600.0, 76.0], 12.0);
    f.fill([40.0, 102.0], [560.0, 9.0], 2.0, t.pressed, f.stroke(1.0, t.icon));
    // The pinch roller marks along the front, the 12-inch mat's where the right roller is.
    for x in [214.0, 300.0, 330.0, 392.0, 418.0] {
        f.fill([x - 3.5, 84.0], [7.0, 7.0], 0.0, Color32::TRANSPARENT, f.stroke(1.0, t.icon));
    }
    for x in [88.0, 418.0] {
        f.fill([x - 8.0, 99.0], [16.0, 14.0], 3.0, t.icon, Stroke::NONE);
    }
    // The Guiding Line.
    f.line(&[[80.0, 78.0], [80.0, 111.0]], 2.0, t.text);
    f.polygon(&[[74.0, 72.0], [86.0, 72.0], [80.0, 80.0]], t.text);
    f.callout([80.0, 72.0], [80.0, 22.0], Align2::LEFT_BOTTOM, 260.0, "Guiding Line: the mat's left edge on it");
    // The buttons, at the right-hand end.
    f.fill([524.0, 50.0], [76.0, 46.0], 6.0, t.surface_raised, f.stroke(1.0, t.icon));
    for (k, c) in [[540.0, 60.0], [584.0, 60.0], [540.0, 86.0], [584.0, 86.0]].iter().enumerate() {
        f.circle(*c, 6.0, t.hover, f.stroke(1.0, t.icon));
        if k == 3 {
            f.circle(*c, 9.0, Color32::TRANSPARENT, f.stroke(2.0, t.accent));
            f.line(&[[c[0] - 3.0, c[1] + 1.5], [c[0], c[1] - 1.5], [c[0] + 3.0, c[1] + 1.5]], 1.5, t.icon);
        }
    }
    f.circle([562.0, 73.0], 5.0, t.hover, f.stroke(1.0, t.icon));
    f.callout([584.0, 50.0], [584.0, 22.0], Align2::CENTER_BOTTOM, 100.0, "Media Load");
    // The mat going in.
    let (mx, my, mw) = (80.0, 128.0, 346.0);
    f.within([0.0, 120.0], [640.0, 170.0]).mat([mx, my], [mw, 200.0], 11.0, (mw - 22.0) / 12.0);
    f.paper([mx + 11.0, my + 11.0], [4.25 * 27.0, 5.5 * 27.0]);
    f.arrow(&[[mx + mw / 2.0 + 60.0, 262.0], [mx + mw / 2.0 + 60.0, 150.0]], 3.0, t.accent);
    f.callout([418.0, 112.0], [460.0, 140.0], Align2::LEFT_TOP, 160.0, "The right pinch roller, at the 12-inch mat's mark");
    f.words([460.0, 206.0], Align2::LEFT_TOP, 160.0, "Pushed straight in, against the rollers", t.text);
}

fn test_card(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 36.0 / 25.4;
    let (x, y) = (60.0, 26.0);
    f.paper([x, y], [108.0 * mm, 140.0 * mm]);
    let (cx, cy, cw, ch) = (x + 10.0 * mm, y + 10.0 * mm, 63.0 * mm, 88.0 * mm);
    f.card([cx, cy], [cw, ch], CUT, 1.8);
    f.dim([x, cy + ch / 2.0], [cx, cy + ch / 2.0], "10.0", [x - 6.0, cy + ch / 2.0], Align2::RIGHT_CENTER, On::Edge);
    f.dim([cx + cw / 2.0, y], [cx + cw / 2.0, cy], "10.0", [cx + cw / 2.0, y - 3.0], Align2::CENTER_BOTTOM, On::Edge);
    f.dim([cx, cy + ch + 12.0], [cx + cw, cy + ch + 12.0], "63.0 mm", [cx + cw / 2.0, cy + ch + 16.0], Align2::CENTER_TOP, On::Paper);
    f.dim([cx + cw + 12.0, cy], [cx + cw + 12.0, cy + ch], "88.0 mm", [x + 108.0 * mm + 6.0, cy + ch / 2.0], Align2::LEFT_CENTER, On::Edge);
    // Which way is which on the mat.
    let (ax, ay) = (330.0, 60.0);
    f.arrow(&[[ax, ay], [ax + 80.0, ay]], 1.5, t.accent);
    f.arrow(&[[ax, ay], [ax, ay + 80.0]], 1.5, t.accent);
    f.label([ax + 88.0, ay], Align2::LEFT_CENTER, "Across the mat");
    f.label([ax + 8.0, ay + 80.0], Align2::LEFT_CENTER, "Down the mat");
    f.words([ax, ay + 112.0], Align2::LEFT_TOP, 200.0, "The paper's top-left corner is the mat's.", t.text_muted);
}

fn whole_mat(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 0.9;
    let (x, y) = (40.0, 18.0);
    f.paper([x, y], [215.9 * mm, 279.4 * mm]);
    let (sx, sy, sw, sh) = (x + 10.0 * mm, y + 10.0 * mm, 190.0 * mm, 250.0 * mm);
    f.dashed(&[[sx, sy], [sx + sw, sy + sh]], 1.0, INK.gamma_multiply(0.45), 5.0, 4.0);
    f.dashed(&[[sx + sw, sy], [sx, sy + sh]], 1.0, INK.gamma_multiply(0.45), 5.0, 4.0);
    f.fill([sx, sy], [sw, sh], 0.0, Color32::TRANSPARENT, f.stroke(1.8, CUT));
    let c = [sx + sw / 2.0, sy + sh / 2.0];
    f.circle(c, 15.0 * mm, Color32::TRANSPARENT, f.stroke(1.8, CUT));
    f.badge([c[0] + 22.0, c[1] - 18.0], "1");
    f.badge([sx + sw - 14.0, sy + 14.0], "2");
    f.text([sx + sw * 0.72, sy + sh * 0.25], Align2::CENTER_CENTER, "314.0", type_size::CAPTION, INK, false);
    f.dim([x, sy + sh * 0.85], [sx, sy + sh * 0.85], "10.0", [x + 14.0, sy + sh * 0.85], Align2::LEFT_CENTER, On::Paper);
    f.dim([sx + sw * 0.3, y], [sx + sw * 0.3, sy], "10.0", [sx + sw * 0.3 + 6.0, y + 5.0], Align2::LEFT_CENTER, On::Paper);
    let right = x + 215.9 * mm + 14.0;
    f.dim([right, sy], [right, sy + sh], "250.0 mm", [right + 6.0, sy + sh / 2.0], Align2::LEFT_CENTER, On::Figure);
    let below = y + 279.4 * mm + 8.0;
    f.dim([sx, below], [sx + sw, below], "190.0 mm", [sx + sw / 2.0, below + 4.0], Align2::CENTER_TOP, On::Figure);
    let lx = 340.0;
    f.badge([lx, 80.0], "1");
    f.words([lx + 16.0, 80.0], Align2::LEFT_CENTER, 180.0, "The circle inside, first", t.text);
    f.badge([lx, 112.0], "2");
    f.words([lx + 16.0, 112.0], Align2::LEFT_CENTER, 180.0, "Then the square round it", t.text);
    f.words([lx - 9.0, 146.0], Align2::LEFT_TOP, 200.0, "Both diagonals 314.0 mm when it's square.", t.text_muted);
}

/// The layers a blade goes into, in section, and the blade at `tip`.
fn section_cut(f: &Fig, x: f32, w: f32, layers: &[(f32, f32, Color32)], tip: f32) {
    for (top, bottom, fill) in layers {
        f.fill([x, *top], [w, bottom - top], 0.0, *fill, f.stroke(0.8, PAPER_EDGE));
    }
    let c = x + w / 2.0;
    let first = layers.first().map_or(tip, |l| l.0);
    f.line(&[[c, first], [c, tip]], 1.5, CUT);
    f.part([c - 9.0, 22.0], [18.0, 38.0], 4.0);
    f.polygon(&[[c - 6.0, 60.0], [c + 6.0, 60.0], [c, tip]], f.t.icon);
}

fn blade_depth(f: &Fig, _: &[String]) {
    let t = &f.t;
    let layers = [(96.0, 112.0, PAPER), (112.0, 146.0, MAT)];
    let cases: [(f32, f32, &str, bool); 3] = [
        (20.0, 104.0, "Too little: still attached in places", false),
        (220.0, 116.0, "Through the card, the mat lightly scored", true),
        (420.0, 136.0, "Too much: scored deep into the mat", false),
    ];
    for (x, tip, words, good) in cases {
        section_cut(f, x, 160.0, &layers, tip);
        if tip > 112.0 {
            f.line(&[[x + 80.0, 112.0], [x + 80.0, tip]], 2.0, MAT_EDGE.gamma_multiply(0.6));
        }
        f.words([x + 80.0, 158.0], Align2::CENTER_TOP, 150.0, words, if good { t.text } else { t.text_muted });
        if good {
            f.tick([x + 80.0, 200.0]);
        }
    }
    f.text([22.0, 104.0], Align2::LEFT_CENTER, "Card", type_size::CAPTION, INK, false);
    f.text([22.0, 129.0], Align2::LEFT_CENTER, "Mat", type_size::CAPTION, INK, false);
    f.dim([258.0, 60.0], [258.0, 116.0], "Depth", [264.0, 80.0], Align2::LEFT_CENTER, On::Figure);
}

fn cut_result(f: &Fig, _: &[String]) {
    let t = &f.t;
    let cases = [
        "Clean: drops out all round",
        "Still attached in places: a little more depth or force, or another pass",
        "Torn corners: slower, or a new blade",
        "Two grooves: the passes don't run in one",
    ];
    for (k, words) in cases.iter().enumerate() {
        let x = 16.0 + k as f32 * 146.0;
        f.paper([x, 16.0], [130.0, 110.0]);
        let (cx, cy, cw, ch) = (x + 33.0, 24.0, 64.0, 90.0);
        match k {
            0 => {
                f.fill([cx, cy], [cw, ch], 4.0, MAT, f.stroke(1.5, CUT));
                f.tick([cx + cw / 2.0, cy + ch / 2.0]);
            }
            1 => f.dashed_rect([cx, cy], [cw, ch], 1.5, CUT, 16.0, 7.0),
            2 => {
                f.line(&[[cx + 8.0, cy], [cx + cw - 8.0, cy]], 1.5, CUT);
                f.line(&[[cx + cw, cy + 8.0], [cx + cw, cy + ch - 8.0]], 1.5, CUT);
                f.line(&[[cx + cw - 8.0, cy + ch], [cx + 8.0, cy + ch]], 1.5, CUT);
                f.line(&[[cx, cy + ch - 8.0], [cx, cy + 8.0]], 1.5, CUT);
                for (ox, oy, sx, sy) in [(cx, cy, 1.0, 1.0), (cx + cw, cy, -1.0, 1.0), (cx + cw, cy + ch, -1.0, -1.0), (cx, cy + ch, 1.0, -1.0)] {
                    f.line(
                        &[
                            [ox, oy + 8.0 * sy],
                            [ox + 3.0 * sx, oy + 5.0 * sy],
                            [ox + 1.0 * sx, oy + 2.0 * sy],
                            [ox + 5.0 * sx, oy + 2.5 * sy],
                            [ox + 8.0 * sx, oy],
                        ],
                        1.5,
                        CUT,
                    );
                }
            }
            _ => {
                f.card([cx, cy], [cw, ch], CUT, 1.2);
                f.card([cx + 2.5, cy + 1.5], [cw, ch], CUT, 1.2);
            }
        }
        f.words([x + 65.0, 136.0], Align2::CENTER_TOP, 136.0, words, if k == 0 { t.text } else { t.text_muted });
    }
}

fn kiss_cut(f: &Fig, _: &[String]) {
    let t = &f.t;
    let backing = Color32::from_rgb(0xEC, 0xEA, 0xE0);
    let layers = [(90.0, 104.0, TEAL), (104.0, 118.0, backing), (118.0, 140.0, MAT)];
    section_cut(f, 30.0, 250.0, &layers, 106.0);
    section_cut(f, 320.0, 250.0, &layers, 121.0);
    for x in [30.0, 320.0] {
        f.text([x + 6.0, 97.0], Align2::LEFT_CENTER, "Vinyl", type_size::CAPTION, Color32::WHITE, false);
        f.text([x + 6.0, 111.0], Align2::LEFT_CENTER, "Backing", type_size::CAPTION, INK, false);
        f.text([x + 6.0, 129.0], Align2::LEFT_CENTER, "Mat", type_size::CAPTION, INK, false);
    }
    f.words([155.0, 152.0], Align2::CENTER_TOP, 240.0, "Kiss cut: through the vinyl, the backing whole", t.text);
    f.words([445.0, 152.0], Align2::CENTER_TOP, 240.0, "Cut right through: the backing too", t.text);
}

/// Letters drawn with lines, so they can be drawn mirrored: each a list of lines in a box
/// 0.6 wide and 1 high.
fn glyph(c: char) -> &'static [&'static [P]] {
    match c {
        'H' => &[&[[0.0, 0.0], [0.0, 1.0]], &[[0.6, 0.0], [0.6, 1.0]], &[[0.0, 0.5], [0.6, 0.5]]],
        'T' => &[&[[0.0, 0.0], [0.6, 0.0]], &[[0.3, 0.0], [0.3, 1.0]]],
        'V' => &[&[[0.0, 0.0], [0.3, 1.0], [0.6, 0.0]]],
        '1' => &[&[[0.12, 0.2], [0.34, 0.0], [0.34, 1.0]], &[[0.1, 1.0], [0.56, 1.0]]],
        '2' => &[&[[0.02, 0.2], [0.15, 0.03], [0.45, 0.03], [0.58, 0.2], [0.56, 0.38], [0.02, 1.0], [0.6, 1.0]]],
        '3' => &[&[[0.02, 0.03], [0.58, 0.03], [0.28, 0.42], [0.5, 0.45], [0.6, 0.62], [0.58, 0.85], [0.42, 0.98], [0.15, 0.98], [0.0, 0.85]]],
        _ => &[],
    }
}

/// `text` in drawn letters `h` high, from `at`, mirrored if `mirror`.
fn drawn_words(f: &Fig, at: P, h: f32, text: &str, mirror: bool, colour: Color32) {
    let advance = 0.85 * h;
    let width = advance * text.chars().count() as f32;
    for (k, c) in text.chars().enumerate() {
        for stroke in glyph(c) {
            let pts: Vec<P> = stroke
                .iter()
                .map(|[gx, gy]| {
                    let x = k as f32 * advance + gx * h;
                    [if mirror { at[0] + width - x } else { at[0] + x }, at[1] + gy * h]
                })
                .collect();
            f.line(&pts, h * 0.16, colour);
        }
    }
}

fn iron_on(f: &Fig, _: &[String]) {
    let t = &f.t;
    let carrier = Color32::from_rgb(0xD5, 0xDA, 0xE1);
    f.mat([20.0, 40.0], [270.0, 150.0], 8.0, 254.0 / 9.0);
    f.fill([30.0, 50.0], [250.0, 130.0], 0.0, carrier, f.stroke(1.0, PAPER_EDGE));
    for k in 0..4 {
        let x = 60.0 + k as f32 * 60.0;
        f.line(&[[x, 54.0], [x - 24.0, 176.0]], 1.0, Color32::from_white_alpha(140));
    }
    drawn_words(f, [62.0, 98.0], 30.0, "HTV 123", true, INK.gamma_multiply(0.85));
    let (bx, by, bw, bh) = (48.0, 84.0, 214.0, 58.0);
    f.fill([bx, by], [bw, bh], 0.0, Color32::TRANSPARENT, f.stroke(1.5, CUT));
    for x in [80.0, 104.0, 128.0, 156.0, 178.0, 204.0, 232.0] {
        f.line(&[[x, by], [x, by + 11.0]], 1.2, CUT);
        f.line(&[[x, by + bh - 11.0], [x, by + bh]], 1.2, CUT);
    }
    f.callout([bx + 6.0, by], [40.0, 22.0], Align2::LEFT_BOTTOM, 120.0, "Weeding box");
    f.callout([178.0, by + 4.0], [190.0, 22.0], Align2::LEFT_BOTTOM, 120.0, "Weeding lines");
    f.words([155.0, 198.0], Align2::CENTER_TOP, 260.0, "On the mat: shiny side down, cut mirrored", t.text);
    f.arrow(&[[300.0, 115.0], [348.0, 115.0]], 2.0, t.accent);
    f.words([324.0, 106.0], Align2::CENTER_BOTTOM, 50.0, "Weed, press", t.text_muted);
    let fabric = Color32::from_rgb(0x4A, 0x63, 0x80);
    f.fill([360.0, 50.0], [240.0, 130.0], 8.0, fabric, Stroke::NONE);
    drawn_words(f, [388.0, 98.0], 30.0, "HTV 123", false, Color32::WHITE);
    f.words([480.0, 198.0], Align2::CENTER_TOP, 240.0, "Pressed onto fabric: it reads the right way", t.text);
}

fn fold_lines(f: &Fig, _: &[String]) {
    let t = &f.t;
    let (x, y, w, h) = (30.0, 30.0, 220.0, 132.0);
    f.paper([x, y], [w, h]);
    f.fill([x, y], [w, h], 0.0, Color32::TRANSPARENT, f.stroke(1.8, CUT));
    let rows: [(f32, &str, &str); 3] = [
        (y + 33.0, "Score a fold", "Scored first: the card bends cleanly along it"),
        (y + 66.0, "Perforate: Perforated", "Tears along its line, and holds while handled"),
        (y + 99.0, "Perforate: Dashed", "Even dashes, a cut at each end"),
    ];
    for (k, (ly, name, what)) in rows.iter().enumerate() {
        match k {
            0 => f.line(&[[x, *ly], [x + w, *ly]], 2.0, FOLD),
            1 => f.dashed(&[[x, *ly], [x + w, *ly]], 1.5, CUT, 3.0, 2.5),
            _ => f.dashed(&[[x, *ly], [x + w, *ly]], 1.5, CUT, 12.0, 6.0),
        }
        f.line(&[[x + w + 4.0, *ly], [x + w + 22.0, *ly]], 1.0, t.text_muted);
        f.text([x + w + 28.0, ly - 8.0], Align2::LEFT_CENTER, name, type_size::SMALL, t.text, true);
        f.words([x + w + 28.0, ly + 1.0], Align2::LEFT_TOP, 260.0, what, t.text_muted);
    }
}

/// A five-pointed star round `c`.
fn star(f: &Fig, c: P, r: f32, colour: Color32) {
    let pts: Vec<P> = (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            [c[0] + rr * a.cos(), c[1] + rr * a.sin()]
        })
        .collect();
    let centre = f.at(c);
    for i in 0..10 {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % 10)) else { continue };
        f.p.add(Shape::convex_polygon(vec![centre, f.at(*a), f.at(*b)], colour, Stroke::NONE));
    }
}

fn mats_by_colour(f: &Fig, _: &[String]) {
    let t = &f.t;
    let size = 136.0;
    let panels = ["On the canvas", "Mat 1: the circle's colour", "Mat 2: the star's", "Mat 1, attached: as on the canvas"];
    for (k, words) in panels.iter().enumerate() {
        let x = 20.0 + k as f32 * 154.0;
        f.mat([x, 24.0], [size, size], 6.0, (size - 12.0) / 6.0);
        f.words([x + size / 2.0, 170.0], Align2::CENTER_TOP, 146.0, words, t.text);
        let (gx, gy) = (x + 6.0, 30.0);
        match k {
            0 => {
                f.circle([gx + 34.0, gy + 40.0], 20.0, RED, Stroke::NONE);
                f.fill([gx + 92.0, gy + 16.0], [16.0, 16.0], 0.0, RED, Stroke::NONE);
                star(f, [gx + 76.0, gy + 92.0], 22.0, TEAL);
            }
            1 => {
                f.circle([gx + 22.0, gy + 22.0], 20.0, RED, Stroke::NONE);
                f.fill([gx + 46.0, gy + 2.0], [16.0, 16.0], 0.0, RED, Stroke::NONE);
            }
            2 => star(f, [gx + 24.0, gy + 26.0], 22.0, TEAL),
            _ => {
                f.circle([gx + 34.0, gy + 40.0], 20.0, RED, Stroke::NONE);
                f.fill([gx + 92.0, gy + 16.0], [16.0, 16.0], 0.0, RED, Stroke::NONE);
                f.dashed(&[[gx + 54.0, gy + 34.0], [gx + 92.0, gy + 26.0]], 1.0, t.accent, 3.0, 2.0);
            }
        }
    }
}

fn tiles(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 0.8;
    let (x, y) = (40.0, 20.0);
    let (tw, th, over) = (100.0 * mm, 130.0 * mm, 10.0 * mm);
    let edge = Color32::from_rgb(0x5C, 0x6B, 0x73);
    for row in 0..2 {
        for col in 0..2 {
            let (tx, ty) = (x + col as f32 * (tw - over), y + row as f32 * (th - over));
            f.fill([tx, ty], [tw, th], 0.0, PAPER.gamma_multiply(0.9), f.stroke(1.0, edge));
        }
    }
    f.fill([x + tw - over, y], [over, 2.0 * th - over], 0.0, edge.gamma_multiply(0.18), Stroke::NONE);
    f.fill([x, y + th - over], [2.0 * tw - over, over], 0.0, edge.gamma_multiply(0.18), Stroke::NONE);
    let (w, h) = (2.0 * tw - over, 2.0 * th - over);
    for (n, (bx, by)) in [(x + 12.0, y + 12.0), (x + w - 12.0, y + 12.0), (x + 12.0, y + h - 12.0), (x + w - 12.0, y + h - 12.0)].iter().enumerate() {
        f.badge([*bx, *by], &(n + 1).to_string());
    }
    f.circle([x + w / 2.0, y + h / 2.0], 90.0 * mm, Color32::TRANSPARENT, f.stroke(1.8, CUT));
    let cross = |c: P, n: &str| {
        f.line(&[[c[0] - 5.0, c[1]], [c[0] + 5.0, c[1]]], 1.2, INK);
        f.line(&[[c[0], c[1] - 5.0], [c[0], c[1] + 5.0]], 1.2, INK);
        f.text([c[0] + 4.0, c[1] - 4.0], Align2::LEFT_BOTTOM, n, type_size::CAPTION, INK, false);
    };
    cross([x + tw - over / 2.0, y + 44.0], "1");
    cross([x + tw - over / 2.0, y + h - 44.0], "2");
    cross([x + 40.0, y + th - over / 2.0], "3");
    cross([x + w - 40.0, y + th - over / 2.0], "4");
    let lx = 250.0;
    f.words([lx, 40.0], Align2::LEFT_TOP, 280.0, "Four tiles of 100 × 130 mm, numbered", t.text);
    f.words([lx, 80.0], Align2::LEFT_TOP, 280.0, "The shaded strips: where each overlaps the next by 10 mm", t.text);
    f.words([lx, 136.0], Align2::LEFT_TOP, 280.0, "Numbered crosses: match them to join the tiles", t.text);
}

fn roll(f: &Fig, _: &[String]) {
    let t = &f.t;
    f.body([20.0, 34.0], [560.0, 64.0], 12.0);
    f.fill([40.0, 84.0], [520.0, 8.0], 2.0, t.pressed, f.stroke(1.0, t.icon));
    f.line(&[[90.0, 66.0], [90.0, 92.0]], 2.0, t.text);
    f.polygon(&[[84.0, 60.0], [96.0, 60.0], [90.0, 68.0]], t.text);
    f.callout([90.0, 60.0], [120.0, 16.0], Align2::LEFT_CENTER, 300.0, "Its left edge on the Guiding Line, no mat");
    // The vinyl from the roll, with the shapes cut in it.
    let vinyl = Color32::from_rgb(0x8F, 0xD3, 0xC8);
    f.fill([90.0, 92.0], [330.0, 118.0], 0.0, vinyl, f.stroke(1.0, PAPER_EDGE));
    f.circle([140.0, 134.0], 22.0, Color32::TRANSPARENT, f.stroke(1.5, CUT));
    f.fill([186.0, 112.0], [44.0, 44.0], 0.0, Color32::TRANSPARENT, f.stroke(1.5, CUT));
    f.fill([250.0, 118.0], [70.0, 36.0], 6.0, Color32::TRANSPARENT, f.stroke(1.5, CUT));
    f.dashed(&[[90.0, 174.0], [420.0, 174.0]], 1.2, t.accent, 6.0, 4.0);
    f.words([430.0, 174.0], Align2::LEFT_CENTER, 160.0, "Fed out to just below the cut", t.text);
    // The roll, in front.
    f.fill([70.0, 210.0], [370.0, 28.0], 14.0, vinyl.gamma_multiply(0.85), f.stroke(1.2, t.icon));
    f.line(&[[80.0, 218.0], [430.0, 218.0]], 1.0, Color32::from_white_alpha(150));
    f.body([56.0, 240.0], [398.0, 10.0], 3.0);
    f.words([460.0, 234.0], Align2::LEFT_CENTER, 130.0, "The roll, on its Roll Feeder", t.text);
    f.arrow(&[[372.0, 200.0], [372.0, 104.0]], 2.5, t.accent);
}

fn long_mat(f: &Fig, _: &[String]) {
    let inch = 9.6;
    let border = 5.0;
    f.mat([40.0, 20.0], [12.0 * inch + 2.0 * border, 12.0 * inch + 2.0 * border], border, inch);
    f.label([40.0 + 6.0 * inch + border, 20.0 + 12.0 * inch + 2.0 * border + 8.0], Align2::CENTER_TOP, "12 × 12 in");
    let (mx, my) = (230.0, 20.0);
    f.mat([mx, my], [12.0 * inch + 2.0 * border, 24.0 * inch + 2.0 * border], border, inch);
    f.label([mx + 6.0 * inch + border, my + 24.0 * inch + 2.0 * border + 8.0], Align2::CENTER_TOP, "12 × 24 in");
    let mm = inch / 25.4;
    let (gx, gy) = (mx + border, my + border);
    f.paper([gx, gy + 520.0 * mm], [8.5 * inch, 90.0 * mm]);
    f.fill([gx + 10.0 * mm, gy + 540.0 * mm], [50.0 * mm, 50.0 * mm], 0.0, Color32::TRANSPARENT, f.stroke(1.8, CUT));
    let dx = mx + 12.0 * inch + 2.0 * border + 14.0;
    f.dim([dx, gy], [dx, gy + 540.0 * mm], "540 mm", [dx + 6.0, gy + 270.0 * mm], Align2::LEFT_CENTER, On::Figure);
    f.callout([gx + 35.0 * mm, gy + 575.0 * mm], [dx + 30.0, gy + 600.0 * mm], Align2::LEFT_CENTER, 140.0, "The 50 mm square, 10 mm in");
}

fn pen_gap(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 2.6;
    for (k, (dx, dy, words)) in
        [(0.0, 0.0, "Even: 2 mm all round"), (3.5, -2.5, "Uneven: the holders don't line up with each other")].iter().enumerate()
    {
        let x = 50.0 + k as f32 * 260.0;
        let y = 24.0;
        f.paper([x - 10.0, y - 4.0], [54.0 * mm + 20.0, 54.0 * mm + 8.0]);
        f.fill([x, y], [54.0 * mm, 54.0 * mm], 0.0, Color32::TRANSPARENT, f.stroke(1.8, CUT));
        f.fill([x + 2.0 * mm + dx, y + 2.0 * mm + dy], [50.0 * mm, 50.0 * mm], 0.0, Color32::TRANSPARENT, f.stroke(1.8, PEN));
        if k == 0 {
            f.dim([x + 40.0 * mm, y], [x + 40.0 * mm, y + 2.0 * mm], "2 mm", [x + 40.0 * mm + 6.0, y - 5.0], Align2::LEFT_BOTTOM, On::Edge);
        }
        f.words([x + 27.0 * mm, y + 54.0 * mm + 14.0], Align2::CENTER_TOP, 220.0, words, if k == 0 { t.text } else { t.text_muted });
    }
    f.text([50.0 + 27.0 * mm, 24.0 + 27.0 * mm - 8.0], Align2::CENTER_CENTER, "Drawn, 50 mm", type_size::CAPTION, PEN, false);
    f.text([50.0 + 27.0 * mm, 24.0 + 27.0 * mm + 8.0], Align2::CENTER_CENTER, "Cut, 54 mm", type_size::CAPTION, CUT, false);
}

fn stages(f: &Fig, _: &[String]) {
    let t = &f.t;
    let words = ["1 of 3: the pen draws", "2 of 3: the fold is scored", "3 of 3: the blade cuts"];
    for (k, what) in words.iter().enumerate() {
        let x = 20.0 + k as f32 * 212.0;
        let (cx, cy, cw, ch) = (x + 14.0, 30.0, 156.0, 104.0);
        f.paper([x, 22.0], [172.0, 120.0]);
        for i in 0..3 {
            let ly = cy + 30.0 + i as f32 * 16.0;
            let pts: Vec<P> = (0..12).map(|j| [cx + cw / 2.0 + 14.0 + j as f32 * 4.5, ly + if j % 2 == 0 { -3.0 } else { 3.0 }]).collect();
            f.line(&pts, 1.2, PEN);
        }
        if k >= 1 {
            f.line(&[[cx + cw / 2.0, cy], [cx + cw / 2.0, cy + ch]], 2.0, FOLD);
        }
        if k >= 2 {
            f.fill([cx, cy], [cw, ch], 3.0, Color32::TRANSPARENT, f.stroke(1.8, CUT));
        }
        f.words([x + 86.0, 152.0], Align2::CENTER_TOP, 190.0, what, t.text);
        if k < 2 {
            f.arrow(&[[x + 178.0, 82.0], [x + 206.0, 82.0]], 1.5, t.accent);
        }
    }
}

fn foil_layers(f: &Fig, _: &[String]) {
    let t = &f.t;
    // Pressing: the stylus, and the grooves it leaves.
    let surface = |x: f32, w: f32, top: f32| -> Vec<P> {
        let mut pts = vec![[x, top]];
        let mut gx = x + 14.0;
        while gx < x + w - 14.0 {
            pts.extend([[gx, top], [gx + 3.0, top + 4.0], [gx + 6.0, top]]);
            gx += 16.0;
        }
        pts.push([x + w, top]);
        pts
    };
    let card = |x: f32, w: f32, top: f32| {
        f.fill([x, top], [w, 14.0], 0.0, GOLD, Stroke::NONE);
        f.fill([x, top + 14.0], [w, 18.0], 0.0, MAT, f.stroke(0.8, PAPER_EDGE));
        f.line(&surface(x, w, top), 1.2, Color32::from_rgb(0x8A, 0x6A, 0x1C));
    };
    card(20.0, 170.0, 110.0);
    let c = 20.0 + 14.0 + 16.0 * 6.0 + 3.0;
    f.part([c - 9.0, 40.0], [18.0, 50.0], 4.0);
    f.fill([c - 2.0, 90.0], [4.0, 16.0], 1.0, t.icon, Stroke::NONE);
    f.circle([c, 109.0], 3.0, t.icon, Stroke::NONE);
    f.words([105.0, 156.0], Align2::CENTER_TOP, 180.0, "The stylus presses grooves into the mirror card", t.text);
    // The foil card, cut.
    f.fill([230.0, 30.0], [150.0, 112.0], 0.0, GOLD, Stroke::NONE);
    for k in 0..6 {
        let y = 44.0 + k as f32 * 16.0;
        f.line(&[[240.0, y], [370.0, y - 10.0]], 1.0, Color32::from_rgb(0x8A, 0x6A, 0x1C));
    }
    f.card([270.0, 36.0], [72.0, 100.0], CUT, 1.8);
    f.words([305.0, 156.0], Align2::CENTER_TOP, 180.0, "Then the foil cards are cut, the mat not moved", t.text);
    // Later, the clear sticker on top.
    card(420.0, 180.0, 110.0);
    f.fill([420.0, 96.0], [180.0, 12.0], 0.0, Color32::from_rgba_unmultiplied(0xBF, 0xE3, 0xF5, 170), f.stroke(0.8, PAPER_EDGE));
    for k in 0..7 {
        let x = 430.0 + k as f32 * 24.0;
        f.fill([x, 98.0], [12.0, 4.0], 1.0, INKS.get(k % 4).map_or(INK, |i| i.2), Stroke::NONE);
    }
    f.text([424.0, 82.0], Align2::LEFT_CENTER, "Clear sticker, printed", type_size::CAPTION, t.text_muted, false);
    f.words([510.0, 156.0], Align2::CENTER_TOP, 190.0, "In 3.11, the printed clear sticker on top", t.text);
}

/// The ET-2980 from the front: its rear paper feeder behind, the ink tanks at the front right,
/// the output tray at the front. `w` wide from `x`, `y`.
fn printer_front(f: &Fig, x: f32, y: f32, w: f32) {
    let t = &f.t;
    let h = w * 0.5;
    f.fill([x + w * 0.2, y], [w * 0.6, h * 0.35], 2.0, t.hover.gamma_multiply(0.8), f.stroke(1.0, t.icon));
    f.fill([x + w * 0.3, y + h * 0.06], [w * 0.4, h * 0.3], 0.0, PAPER, f.stroke(0.8, PAPER_EDGE));
    f.body([x, y + h * 0.3], [w, h * 0.7], 8.0);
    f.line(&[[x + 4.0, y + h * 0.48], [x + w - 4.0, y + h * 0.48]], 1.0, t.icon);
    f.fill([x + w * 0.3, y + h * 0.78], [w * 0.4, h * 0.1], 2.0, t.pressed, f.stroke(1.0, t.icon));
    let (ux, uw) = (x + w * 0.78, w * 0.18);
    f.fill([ux, y + h * 0.55], [uw, h * 0.4], 3.0, t.surface_raised, f.stroke(1.0, t.icon));
    for (k, ink) in INKS.iter().enumerate() {
        let tx = ux + 3.0 + k as f32 * (uw - 6.0) / 4.0;
        f.fill([tx, y + h * 0.62], [(uw - 6.0) / 4.0 - 2.0, h * 0.26], 1.0, ink.2, Stroke::NONE);
    }
}

fn printer_setup(f: &Fig, _: &[String]) {
    let t = &f.t;
    printer_front(f, 24.0, 40.0, 150.0);
    for k in 0..3 {
        let r = 10.0 + k as f32 * 8.0;
        f.arc([99.0, 36.0], r, -2.4, -0.74, 1.5, t.accent);
    }
    f.words([99.0, 130.0], Align2::CENTER_TOP, 170.0, "On the computer's Wi-Fi, or by USB at its back", t.text);
    f.arrow(&[[190.0, 80.0], [222.0, 80.0]], 1.5, t.accent);
    // The system's printer settings.
    let (wx, wy, ww) = (232.0, 24.0, 190.0);
    f.fill([wx, wy], [ww, 100.0], 6.0, t.surface_raised, f.stroke(1.0, t.icon));
    f.fill([wx, wy], [ww, 22.0], 6.0, t.hover, Stroke::NONE);
    f.text([wx + 10.0, wy + 11.0], Align2::LEFT_CENTER, "Printers", type_size::CAPTION, t.text, true);
    f.fill([wx + 6.0, wy + 30.0], [ww - 12.0, 28.0], 4.0, t.accent_soft, Stroke::NONE);
    f.text([wx + 14.0, wy + 44.0], Align2::LEFT_CENTER, "ET-2980, driverless", type_size::CAPTION, t.text, false);
    f.dashed_rect([wx + 6.0, wy + 64.0], [ww - 12.0, 28.0], 1.0, t.icon, 4.0, 3.0);
    f.text([wx + 14.0, wy + 78.0], Align2::LEFT_CENTER, "ET-2980, Epson's driver", type_size::CAPTION, t.text_muted, false);
    f.words([wx + ww / 2.0, 130.0], Align2::CENTER_TOP, 200.0, "A queue in your system's printer settings", t.text);
    f.arrow(&[[436.0, 80.0], [468.0, 80.0]], 1.5, t.accent);
    // Home's checklist.
    let (hx, hy) = (478.0, 44.0);
    f.fill([hx, hy], [146.0, 62.0], 6.0, t.surface_raised, f.stroke(1.0, t.icon));
    f.circle([hx + 18.0, hy + 22.0], 8.0, t.success, Stroke::NONE);
    f.line(&[[hx + 14.0, hy + 22.0], [hx + 17.0, hy + 25.0], [hx + 22.0, hy + 18.0]], 1.5, Color32::WHITE);
    f.text([hx + 32.0, hy + 22.0], Align2::LEFT_CENTER, "Set up the printer", type_size::CAPTION, t.text, true);
    f.text([hx + 32.0, hy + 40.0], Align2::LEFT_CENTER, "Cards print on …", type_size::CAPTION, t.text_muted, false);
    f.words([hx + 73.0, 130.0], Align2::CENTER_TOP, 150.0, "Home ticks it", t.text);
}

fn paper_path(f: &Fig, _: &[String]) {
    let t = &f.t;
    // From the side: the back on the left.
    f.body([60.0, 96.0], [230.0, 86.0], 8.0);
    f.fill([60.0, 82.0], [230.0, 16.0], 3.0, t.hover.gamma_multiply(0.8), f.stroke(1.0, t.icon));
    f.line(&[[96.0, 98.0], [62.0, 20.0]], 4.0, PAPER_EDGE);
    f.line(&[[96.0, 98.0], [62.0, 20.0]], 2.5, PAPER);
    f.body([86.0, 72.0], [20.0, 26.0], 3.0);
    f.fill([290.0, 150.0], [50.0, 6.0], 2.0, t.pressed, f.stroke(1.0, t.icon));
    f.arrow(&[[72.0, 34.0], [92.0, 80.0], [130.0, 124.0], [250.0, 138.0], [326.0, 140.0]], 2.0, t.accent);
    f.text([62.0, 190.0], Align2::LEFT_TOP, "Back", type_size::CAPTION, t.text_muted, false);
    f.text([290.0, 190.0], Align2::RIGHT_TOP, "Front", type_size::CAPTION, t.text_muted, false);
    f.callout([70.0, 26.0], [110.0, 14.0], Align2::LEFT_CENTER, 200.0, "Rear paper feeder");
    f.callout([326.0, 153.0], [326.0, 200.0], Align2::CENTER_TOP, 120.0, "Output tray");
    // The feeder from the front: the paper in the middle between the edge guides.
    let (fx, fy, fw, fh) = (390.0, 20.0, 210.0, 150.0);
    f.body([fx, fy], [fw, fh], 6.0);
    let (px, pw) = (fx + 52.0, 106.0);
    f.paper([px, fy + 18.0], [pw, fh - 18.0]);
    for gx in [px - 12.0, px + pw] {
        f.fill([gx, fy + 40.0], [12.0, 80.0], 2.0, t.surface_raised, f.stroke(1.0, t.icon));
        f.polygon(&[[gx + 2.0, fy + 50.0], [gx + 10.0, fy + 50.0], [gx + 6.0, fy + 56.0]], t.text);
        f.line(&[[gx + 2.0, fy + 58.0], [gx + 10.0, fy + 58.0]], 1.0, t.text);
    }
    f.arrow(&[[px - 40.0, fy + 100.0], [px - 14.0, fy + 100.0]], 1.5, t.accent);
    f.arrow(&[[px + pw + 40.0, fy + 100.0], [px + pw + 14.0, fy + 100.0]], 1.5, t.accent);
    f.text([px + pw / 2.0, fy + 90.0], Align2::CENTER_CENTER, "Printable", type_size::CAPTION, INK, false);
    f.text([px + pw / 2.0, fy + 104.0], Align2::CENTER_CENTER, "side up", type_size::CAPTION, INK, false);
    f.words([fx + fw / 2.0, fy + fh + 10.0], Align2::CENTER_TOP, 220.0, "The edge guides against the paper; no higher than their ▼ mark", t.text);
}

fn marks_ruler(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 0.95;
    let (x, y) = (30.0, 16.0);
    let (w, h, ins) = (215.9 * mm, 279.4 * mm, 8.0 * mm);
    f.paper([x, y], [w, h]);
    reg_marks(f, [x, y], [w, h], mm);
    f.dim([x + ins, y + 40.0], [x + w - ins, y + 40.0], "199.9 mm", [x + w / 2.0, y + 36.0], Align2::CENTER_BOTTOM, On::Paper);
    f.dim([x + 40.0, y + ins], [x + 40.0, y + h - ins], "263.4 mm", [x + 46.0, y + h / 2.0], Align2::LEFT_CENTER, On::Paper);
    // The top-left corner, closer.
    let (zx, zy, zw, zh) = (300.0, 30.0, 236.0, 190.0);
    let z = f.within([zx, zy], [zw, zh]);
    let k = 6.0;
    z.fill([zx, zy], [zw, zh], 0.0, t.field, Stroke::NONE);
    z.paper([zx + 30.0, zy + 30.0], [zw, zh]);
    z.fill([zx + 30.0 + 8.0 * k, zy + 30.0 + 8.0 * k], [5.0 * k, 5.0 * k], 0.0, INK, Stroke::NONE);
    f.fill([zx, zy], [zw, zh], 4.0, Color32::TRANSPARENT, f.stroke(1.0, t.icon));
    f.dim(
        [zx + 30.0, zy + 30.0 + 10.5 * k],
        [zx + 30.0 + 8.0 * k, zy + 30.0 + 10.5 * k],
        "8.0 mm",
        [zx + 30.0 + 4.0 * k, zy + 30.0 + 11.0 * k],
        Align2::CENTER_TOP,
        On::Paper,
    );
    f.dim(
        [zx + 30.0 + 10.5 * k, zy + 30.0],
        [zx + 30.0 + 10.5 * k, zy + 30.0 + 8.0 * k],
        "8.0 mm",
        [zx + 36.0 + 10.5 * k, zy + 30.0 + 4.0 * k],
        Align2::LEFT_CENTER,
        On::Paper,
    );
    f.text([zx + zw / 2.0, zy + zh + 8.0], Align2::CENTER_TOP, "The top-left corner, closer", type_size::CAPTION, t.text_muted, false);
    f.words([zx, zy + zh + 30.0], Align2::LEFT_TOP, zw, "Measure outer edge to outer edge, with a steel rule.", t.text);
}

/// The registration marks on a page at `xy`, `wh` in size, `mm` to the millimetre: the
/// square at the top left and the brackets at the top right and bottom left, 8 mm in, with
/// arms 20 mm long.
fn reg_marks(f: &Fig, [x, y]: P, [w, h]: P, mm: f32) {
    let (inset, arm, sq) = (8.0 * mm, 20.0, 5.0 * mm);
    f.fill([x + inset, y + inset], [sq, sq], 0.0, INK, Stroke::NONE);
    let (r, b) = (x + w - inset, y + h - inset);
    let width = 1.0;
    f.line(&[[r - arm * mm, y + inset], [r, y + inset], [r, y + inset + arm * mm]], width, INK);
    f.line(&[[x + inset, b - arm * mm], [x + inset, b], [x + inset + arm * mm, b]], width, INK);
}

fn margins(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 0.8;
    let (x, y) = (40.0, 16.0);
    let (w, h) = (215.9 * mm, 279.4 * mm);
    f.paper([x, y], [w, h]);
    let band = Color32::from_rgba_unmultiplied(0xE7, 0xA1, 0x3A, 90);
    let m = 3.0 * mm;
    for (bx, by, bw, bh) in [(x, y, w, m), (x, y + h - m, w, m), (x, y + m, m, h - 2.0 * m), (x + w - m, y + m, m, h - 2.0 * m)] {
        f.fill([bx, by], [bw, bh], 0.0, band, Stroke::NONE);
    }
    reg_marks(f, [x, y], [w, h], mm);
    f.dashed_rect([x + 2.0, y + h - 58.0], [60.0, 56.0], 1.0, t.text_faint, 3.0, 3.0);
    // The bottom-left corner, closer.
    let (zx, zy, zw, zh) = (290.0, 26.0, 240.0, 200.0);
    f.dashed(&[[x + 62.0, y + h - 58.0], [zx, zy]], 1.0, t.text_faint, 3.0, 3.0);
    f.dashed(&[[x + 62.0, y + h - 2.0], [zx, zy + zh]], 1.0, t.text_faint, 3.0, 3.0);
    let z = f.within([zx, zy], [zw, zh]);
    let k = 7.0;
    let (ex, ey) = (zx + 24.0, zy + zh - 24.0);
    z.fill([zx, zy], [zw, zh], 0.0, t.field, Stroke::NONE);
    z.paper([ex, zy - 10.0], [zw, ey - zy + 10.0]);
    z.fill([ex, zy - 10.0], [3.0 * k, ey - zy + 10.0], 0.0, band, Stroke::NONE);
    z.fill([ex + 3.0 * k, ey - 3.0 * k], [zw, 3.0 * k], 0.0, band, Stroke::NONE);
    z.line(&[[ex + 8.0 * k, ey - 8.0 * k - 20.0 * k], [ex + 8.0 * k, ey - 8.0 * k], [ex + 8.0 * k + 20.0 * k, ey - 8.0 * k]], 3.5, INK);
    f.fill([zx, zy], [zw, zh], 4.0, Color32::TRANSPARENT, f.stroke(1.0, t.icon));
    f.dim([ex, ey - 13.0 * k], [ex + 8.0 * k, ey - 13.0 * k], "8 mm", [ex + 4.0 * k, ey - 13.5 * k], Align2::CENTER_BOTTOM, On::Paper);
    f.dim([ex + 13.0 * k, ey - 3.0 * k], [ex + 13.0 * k, ey], "3 mm", [ex + 13.0 * k + 6.0, ey - 1.5 * k], Align2::LEFT_CENTER, On::Paper);
    f.words([ex + 10.0 * k, zy + 16.0], Align2::LEFT_TOP, 110.0, "Inset: the mark, whole", INK);
    f.words([ex + 16.0 * k + 6.0, ey - 5.5 * k], Align2::LEFT_CENTER, 80.0, "Printer margin", INK);
    f.text([zx + zw / 2.0, zy + zh + 8.0], Align2::CENTER_TOP, "The bottom-left corner, closer", type_size::CAPTION, t.text_muted, false);
}

fn ink_tanks(f: &Fig, _: &[String]) {
    let t = &f.t;
    printer_front(f, 20.0, 40.0, 180.0);
    f.dashed(&[[160.0, 108.0], [236.0, 30.0]], 1.0, t.text_faint, 3.0, 3.0);
    f.dashed(&[[160.0, 140.0], [236.0, 170.0]], 1.0, t.text_faint, 3.0, 3.0);
    // The tank unit, closer, with example levels.
    let levels = [0.7_f32, 0.45, 0.6, 0.3];
    f.fill([236.0, 30.0], [150.0, 140.0], 6.0, t.surface_raised, f.stroke(1.2, t.icon));
    for (k, (ink, level)) in INKS.iter().zip(levels).enumerate() {
        let tx = 246.0 + k as f32 * 34.0;
        f.fill([tx, 44.0], [28.0, 100.0], 3.0, Color32::from_white_alpha(30), f.stroke(1.0, t.icon));
        f.fill([tx + 1.0, 44.0 + 100.0 * (1.0 - level)], [26.0, 100.0 * level], 2.0, ink.2, Stroke::NONE);
        f.text([tx + 14.0, 158.0], Align2::CENTER_CENTER, ink.0, type_size::CAPTION, t.text, true);
    }
    f.words([311.0, 182.0], Align2::CENTER_TOP, 170.0, "The tanks, front right", t.text);
    // The Printer section's bars.
    let (bx, by) = (420.0, 40.0);
    f.fill([bx, by], [190.0, 124.0], 6.0, t.surface, f.stroke(1.0, t.border));
    for (k, (ink, level)) in INKS.iter().zip(levels).enumerate() {
        let y = by + 22.0 + k as f32 * 26.0;
        f.text([bx + 12.0, y], Align2::LEFT_CENTER, ink.1, type_size::CAPTION, t.text, false);
        f.fill([bx + 76.0, y - 4.0], [100.0, 8.0], 4.0, t.divider, Stroke::NONE);
        f.fill([bx + 76.0, y - 4.0], [100.0 * level, 8.0], 4.0, ink.2, Stroke::NONE);
    }
    f.words([bx + 95.0, 182.0], Align2::CENTER_TOP, 190.0, "Print › Printer, in the app", t.text);
}

fn paper_sizes(f: &Fig, _: &[String]) {
    let t = &f.t;
    let mm = 0.8;
    let (x, y) = (40.0, 18.0);
    f.paper([x, y], [215.9 * mm, 279.4 * mm]);
    f.dashed_rect([x, y], [210.0 * mm, 297.0 * mm], 1.5, t.accent, 6.0, 4.0);
    f.text([x + 8.0, y + 10.0], Align2::LEFT_TOP, "Letter", type_size::SMALL, INK, true);
    f.text([x + 8.0, y + 26.0], Align2::LEFT_TOP, "8½ × 11 in, 216 × 279 mm", type_size::CAPTION, INK, false);
    f.text([x + 8.0, y + 297.0 * mm - 6.0], Align2::LEFT_BOTTOM, "A4", type_size::SMALL, t.accent_text, true);
    f.text([x + 210.0 * mm + 8.0, y + 297.0 * mm - 6.0], Align2::LEFT_BOTTOM, "210 × 297 mm", type_size::CAPTION, t.accent_text, false);
    // The Printer section's warning.
    let (wx, wy, ww) = (270.0, 60.0, 300.0);
    f.fill([wx, wy], [ww, 92.0], 6.0, t.surface_raised, f.stroke(1.0, t.warning));
    f.polygon(&[[wx + 20.0, wy + 14.0], [wx + 30.0, wy + 32.0], [wx + 10.0, wy + 32.0]], t.warning);
    f.words(
        [wx + 40.0, wy + 12.0],
        Align2::LEFT_TOP,
        ww - 52.0,
        "The printer says it has Letter paper loaded, and the sheets are A4. Load A4, or change the paper under Sheet.",
        t.text,
    );
    f.words([wx, wy + 104.0], Align2::LEFT_TOP, ww, "What the Printer section says, from a driverless queue", t.text_muted);
}

fn colour_test(f: &Fig, _: &[String]) {
    let t = &f.t;
    let (px, py) = (170.0, 22.0);
    f.paper([px, py], [204.0, 264.0]);
    let (cw, ch) = (56.0, 78.0);
    for row in 0..3 {
        for col in 0..3 {
            let (x, y) = (px + 12.0 + col as f32 * (cw + 6.0), py + 12.0 + row as f32 * (ch + 6.0));
            let v = 0.62 + (col as f32 - 1.0) * 0.13;
            let s = 0.35 + row as f32 * 0.22;
            let art: Color32 = egui::ecolor::Hsva::new(0.07, s, v, 1.0).into();
            let sky: Color32 = egui::ecolor::Hsva::new(0.58, s * 0.8, (v + 0.15).min(1.0), 1.0).into();
            f.fill([x, y], [cw, ch], 3.0, INK.gamma_multiply(0.9), Stroke::NONE);
            f.fill([x + 4.0, y + 12.0], [cw - 8.0, 30.0], 0.0, sky, Stroke::NONE);
            f.fill([x + 4.0, y + 30.0], [cw - 8.0, 12.0], 0.0, art, Stroke::NONE);
            f.fill([x + 4.0, y + 46.0], [cw - 8.0, 26.0], 0.0, Color32::from_gray(0xE8), Stroke::NONE);
            let n = row * 3 + col + 1;
            f.text([x + cw / 2.0, y + 59.0], Align2::CENTER_CENTER, &n.to_string(), type_size::SMALL, INK, true);
            if n == 2 {
                f.fill([x - 3.0, y - 3.0], [cw + 6.0, ch + 6.0], 5.0, Color32::TRANSPARENT, f.stroke(2.0, t.accent));
            }
        }
    }
    for (col, words) in ["−10", "±0", "+10"].iter().enumerate() {
        f.text([px + 12.0 + cw / 2.0 + col as f32 * (cw + 6.0), py - 4.0], Align2::CENTER_BOTTOM, words, type_size::CAPTION, t.text_muted, false);
    }
    for (row, words) in ["+0", "+15", "+30"].iter().enumerate() {
        f.text([px - 8.0, py + 12.0 + ch / 2.0 + row as f32 * (ch + 6.0)], Align2::RIGHT_CENTER, words, type_size::CAPTION, t.text_muted, false);
    }
    f.words([px - 40.0, py + 12.0], Align2::RIGHT_TOP, 110.0, "Saturation, down", t.text);
    f.words([px + 216.0, py - 4.0], Align2::LEFT_BOTTOM, 160.0, "Brightness, across", t.text);
    f.callout([px + 12.0 + cw * 1.5 + 6.0 + 30.0, py + 30.0], [px + 230.0, py + 46.0], Align2::LEFT_CENTER, 170.0, "Card 2: how cards print now");
    f.words([px + 230.0, py + 100.0], Align2::LEFT_TOP, 180.0, "Enter the numbers of the one closest to the real card.", t.text_muted);
}

fn turn_paper(f: &Fig, _: &[String]) {
    let t = &f.t;
    let sheet = |x: f32, front: bool, top_at_top: bool| {
        f.paper([x, 40.0], [74.0, 96.0]);
        f.text([x + 37.0, 88.0], Align2::CENTER_CENTER, if front { "Front" } else { "Back" }, type_size::SMALL, INK, !front);
        let ty = if top_at_top { 42.0 } else { 130.0 };
        f.fill([x + 2.0, ty], [70.0, 4.0], 0.0, t.accent, Stroke::NONE);
    };
    for (k, (name, like, top)) in [("Side to side", "like a book's page", true), ("Top to bottom", "like a notepad's", false)].iter().enumerate() {
        let x = 30.0 + k as f32 * 320.0;
        sheet(x, true, true);
        sheet(x + 176.0, false, *top);
        if k == 0 {
            f.arc([x + 125.0, 88.0], 40.0, -2.6, -0.54, 1.8, t.text_muted);
            f.head([x + 152.0, 62.0], [x + 160.0, 70.0], t.text_muted);
            f.line(&[[x + 125.0, 36.0], [x + 125.0, 142.0]], 1.0, t.text_faint);
        } else {
            f.arc([x + 125.0, 88.0], 40.0, -2.6, -0.54, 1.8, t.text_muted);
            f.head([x + 152.0, 62.0], [x + 160.0, 70.0], t.text_muted);
            f.line(&[[x + 90.0, 88.0], [x + 160.0, 88.0]], 1.0, t.text_faint);
        }
        f.text([x + 125.0, 156.0], Align2::CENTER_TOP, name, type_size::SMALL, t.text, true);
        f.text([x + 125.0, 174.0], Align2::CENTER_TOP, like, type_size::SMALL, t.text_muted, false);
    }
    f.fill([272.0, 18.0], [18.0, 4.0], 0.0, t.accent, Stroke::NONE);
    f.text([296.0, 20.0], Align2::LEFT_CENTER, "The front's top edge", type_size::CAPTION, t.text_muted, false);
}

fn back_grid(f: &Fig, _: &[String]) {
    let t = &f.t;
    let (x, y, w, h) = (30.0, 30.0, 150.0, 194.0);
    f.paper([x, y], [w, h]);
    for (cx, cy) in [(x + 22.0, y + 22.0), (x + w - 22.0, y + 22.0), (x + 22.0, y + h - 22.0), (x + w - 22.0, y + h - 22.0)] {
        f.line(&[[cx - 9.0, cy], [cx + 9.0, cy]], 1.2, INK);
        f.line(&[[cx, cy - 9.0], [cx, cy + 9.0]], 1.2, INK);
    }
    f.words([x + w / 2.0, y + h + 8.0], Align2::CENTER_TOP, 200.0, "A cross near each corner", t.text);
    f.dashed(&[[x + w - 12.0, y + 12.0], [270.0, 20.0]], 1.0, t.text_faint, 3.0, 3.0);
    f.dashed(&[[x + w - 12.0, y + 32.0], [270.0, 236.0]], 1.0, t.text_faint, 3.0, 3.0);
    // One grid, closer: 0.5 mm squares, 5 mm either side of zero.
    let (gx, gy, n, k) = (270.0, 20.0, 20, 10.8);
    f.paper([gx, gy], [n as f32 * k, n as f32 * k]);
    for i in 0..=n {
        let d = i as f32 * k;
        let (width, colour) = if i == n / 2 {
            (1.6, INK)
        } else if i % 2 == 0 {
            (0.8, INK.gamma_multiply(0.55))
        } else {
            (0.5, INK.gamma_multiply(0.3))
        };
        f.line(&[[gx + d, gy], [gx + d, gy + n as f32 * k]], width, colour);
        f.line(&[[gx, gy + d], [gx + n as f32 * k, gy + d]], width, colour);
    }
    // The cross from the front, showing through: 1.0 mm right and 0.5 mm down.
    let (cx, cy) = (gx + (n as f32 / 2.0 + 2.0) * k, gy + (n as f32 / 2.0 + 1.0) * k);
    let through = Color32::from_rgba_unmultiplied(0xC0, 0x20, 0x40, 170);
    f.line(&[[cx - 9.0 * k, cy], [cx + 9.0 * k, cy]], 3.0, through);
    f.line(&[[cx, cy - 9.0 * k], [cx, cy + 9.0 * k]], 3.0, through);
    f.circle([cx, cy], 4.0, Color32::TRANSPARENT, f.stroke(2.0, t.accent));
    let right = gx + n as f32 * k + 14.0;
    f.text([right, gy + 40.0], Align2::LEFT_CENTER, "Right: 1.0", type_size::SMALL, t.text, true);
    f.text([right, gy + 60.0], Align2::LEFT_CENTER, "Down: 0.5", type_size::SMALL, t.text, true);
    f.words([right, gy + 84.0], Align2::LEFT_TOP, 96.0, "The thick lines are zero.", t.text_muted);
}

fn scanner(f: &Fig, args: &[String]) {
    let t = &f.t;
    let what = args.first().map_or("blank", String::as_str);
    let mm = 0.75;
    // The document cover, open behind; the glass, with the front at the bottom.
    let (bx, by, bw, bh) = (30.0, 52.0, 300.0, 186.0);
    f.fill([bx + 6.0, 10.0], [bw - 12.0, 36.0], 6.0, t.hover.gamma_multiply(0.8), f.stroke(1.0, t.icon));
    f.text([bx + bw / 2.0, 28.0], Align2::CENTER_CENTER, "Document cover, open", type_size::CAPTION, t.text_muted, false);
    f.body([bx, by], [bw, bh], 8.0);
    let (gw, gh) = (297.0 * mm, 216.0 * mm);
    let (gx, gy) = (bx + bw - gw - 20.0, by + bh - gh - 16.0);
    f.fill([gx, gy], [gw, gh], 2.0, Color32::from_rgb(0x2A, 0x33, 0x3A), f.stroke(1.0, t.icon));
    match what {
        "blank" => {
            f.paper([gx, gy], [gw, gh]);
        }
        "chart" => {
            let (cw, ch) = (279.4 * mm, 215.9 * mm);
            let (cx, cy) = (gx + gw - cw, gy + gh - ch);
            f.paper([cx, cy], [cw, ch]);
            for i in 0..6 {
                for j in 0..4 {
                    let c = INKS.get((i + j) % 4).map_or(INK, |x| x.2).gamma_multiply(0.12);
                    f.fill([cx + 14.0 + i as f32 * 32.0, cy + 14.0 + j as f32 * 36.0], [26.0, 30.0], 0.0, c, Stroke::NONE);
                }
            }
            f.text([cx + cw / 2.0, cy + ch / 2.0], Align2::CENTER_CENTER, "Printed side down", type_size::SMALL, INK, true);
        }
        _ => {
            let (cw, ch) = (63.0 * mm, 88.0 * mm);
            let right = gx + gw - 4.0;
            f.paper([right - cw, gy + gh - ch - 4.0], [cw, ch]);
            f.text([right - cw / 2.0, gy + gh - ch / 2.0 - 4.0], Align2::CENTER_CENTER, "Ref.", type_size::CAPTION, INK, false);
            for k in 1..4 {
                let x = right - cw - k as f32 * (cw + 10.0);
                f.fill([x, gy + gh - ch - 4.0], [cw, ch], 3.0, CARD_BACK, Stroke::NONE);
            }
        }
    }
    // The corner mark, at the front right of the glass.
    let (kx, ky) = (gx + gw, gy + gh);
    f.arrow(&[[kx + 4.0, ky + 14.0], [kx - 4.0, ky + 2.0]], 1.0, t.accent);
    f.polygon(&[[kx - 1.0, ky - 1.0], [kx - 12.0, ky - 1.0], [kx - 1.0, ky - 12.0]], t.accent);
    f.text([bx + bw / 2.0, by + bh + 4.0], Align2::CENTER_TOP, "Front", type_size::CAPTION, t.text_muted, false);
    let lx = 352.0;
    let words = match what {
        "blank" => "A blank sheet of the card stock over the whole glass",
        "chart" => "The chart printed side down, against the corner",
        _ => "The reference card and your real cards face down, a little apart",
    };
    f.words([lx, 70.0], Align2::LEFT_TOP, 230.0, words, t.text);
    f.callout([kx - 4.0, ky - 4.0], [lx, 186.0], Align2::LEFT_CENTER, 220.0, "The corner mark, front right");
    f.words([lx, 214.0], Align2::LEFT_TOP, 230.0, "Close the cover before you scan.", t.text_muted);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checklist::{Checklist, Marker};

    /// Every figure in the checklist is one the app draws, and every step you do something
    /// with the machines or the paper in, before Phase 3, has one.
    #[test]
    fn every_figure_is_drawn_and_every_step_at_the_machines_has_one() {
        let list = Checklist::built_in();
        let mut names = std::collections::BTreeSet::new();
        let mut without = Vec::new();
        for (section, step) in list.steps() {
            let mut has = false;
            for m in step.markers() {
                if let Marker::Figure { name, args } = m {
                    if let Err(e) = find(name, args) {
                        panic!("{}: {e}", step.id);
                    }
                    names.insert(name.clone());
                    has = true;
                }
            }
            let early = section.title.is_empty()
                || section.title.starts_with("Before")
                || section.title.starts_with("Phase 1")
                || section.title.starts_with("Phase 2");
            if early && !has && step.id != "about" {
                without.push(step.id.as_str());
            }
        }
        // Installing and making the test files are done on the computer alone.
        assert_eq!(without, ["install", "test-files"]);
        assert!(names.len() >= 30, "{names:?}");
        assert!(find("holders", &["autoblade".into(), "sword".into()]).is_err());
        assert!(find("scanner", &[]).is_err());
        assert!(find("quarter-sheet", &["big".into()]).is_err());
    }

    /// Each figure draws in every appearance, at full size and squeezed, with every word
    /// it can be given.
    #[test]
    fn every_figure_draws() {
        let mut every: Vec<(&str, Vec<String>)> = Vec::new();
        for name in [
            "quarter-sheet",
            "keep-results",
            "holder-stages",
            "bluetooth",
            "bluetooth-pair",
            "bluetooth-found",
            "mat-corner",
            "load-mat",
            "test-card",
            "whole-mat",
            "blade-depth",
            "cut-result",
            "kiss-cut",
            "iron-on",
            "fold-lines",
            "mats-by-colour",
            "tiles",
            "roll",
            "long-mat",
            "pen-gap",
            "stages",
            "foil-layers",
            "printer-setup",
            "paper-path",
            "marks-ruler",
            "margins",
            "ink-tanks",
            "paper-sizes",
            "colour-test",
            "turn-paper",
            "back-grid",
        ] {
            every.push((name, Vec::new()));
        }
        for a in TOOLS {
            for b in TOOLS {
                every.push(("holders", vec![a.0.to_owned(), b.0.to_owned()]));
            }
        }
        for g in ON_GLASS {
            every.push(("scanner", vec![(*g).to_owned()]));
        }
        for mode in [craft_ui::Mode::Light, craft_ui::Mode::Dark, craft_ui::Mode::HighContrast] {
            let ctx = egui::Context::default();
            let t = Tokens::new(mode, craft_ui::Density::default());
            for width in [700.0, 260.0] {
                let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 20_000.0))), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    for (name, args) in &every {
                        let before = ui.cursor().min.y;
                        show(ui, name, args, &t);
                        assert!(ui.cursor().min.y > before + 40.0, "{name} {args:?}");
                    }
                });
                out.textures_delta.clear();
                assert!(!out.shapes.is_empty());
            }
        }
    }
}
