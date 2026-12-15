//! Templates: things made by folding (a tuck box, a box with a lid, an envelope, a folded
//! card, a box for a deck of cards), gift tags and cake toppers, made to the size asked
//! rather than stretched to it, so flaps and tabs stay the size they work at. Each is an
//! outline to cut and, where it folds, its folds as a shape of their own set to Score,
//! grouped with it. Card dividers and counters print, then cut (see [`games`]), and so can a
//! deck box (see [`deck_box`](super::deck_box)). A jigsaw puzzle is cut as lines between its
//! pieces (see [`jigsaw`]). A QR code or barcode prints, or is cut from vinyl (see
//! [`codes`]). A monogram is letters welded into one piece (see [`monogram`]). Paper dice
//! are nets worked out from the solid, their numbers printed or drawn (see [`dice`]). A cone
//! or cylinder is its side unrolled, in pieces when it's too big for the material (see
//! [`rolled`]). A 3D model is unfolded into pieces to fold and glue (see [`papercraft`]).
//! A quilt block is its pieces cut from fabric, each with a seam allowance round it (see
//! [`sewing`]). A life counter is a dial printed on two discs (see [`dial`]). A pillow box is
//! a gift box whose ends close on curved flaps, a gable box one with a handle on its roof, and
//! a box with a hinged lid one whose lid folds over on the back (see [`gift_box`]).

use std::f64::consts::PI;

use super::boolean::{self, Area};
use super::codes::{self, Code, Codes, Finish};
use super::dial::Dial;
use super::dice::{self, Dice};
use super::games;
use super::geom::{self, Bounds, El, Point};
use super::gift_box::{self, Gable, Pillow};
use super::jigsaw::{self, Jigsaw};
use super::monogram::{self, Monogram};
use super::papercraft::{self, Papercraft};
use super::popup::{self, PopUpCard};
use super::rolled::{self, Rolled};
use super::sewing::{self, Quilt};
use super::shadow::{self, ShadowBox};
use super::text::{self, Text};
use super::{Design, Kind, Op, Shape};

/// The smallest a box, a card or a tag can be each way, in millimetres.
pub(super) const MIN_MM: f64 = 15.0;
/// How much bigger an envelope is than its card, each side.
pub const EASE_MM: f64 = 3.0;
/// How much bigger a lid is than its box, each side, to slip over it.
pub const LID_PLAY_MM: f64 = 1.0;
/// The room left between the parts of a template.
pub(super) const GAP_MM: f64 = 10.0;

/// Card sizes, folded, as they're sold: (name, width, height) in millimetres.
pub const CARD_SIZES: [(&str, f64, f64); 5] = [
    ("A2, 4¼ × 5½ in", 107.95, 139.7),
    ("A6, 105 × 148 mm", 105.0, 148.0),
    ("A7, 5 × 7 in", 127.0, 177.8),
    ("Square, 5½ in", 139.7, 139.7),
    ("Mini, 3 × 4 in", 76.2, 101.6),
];

/// The templates there are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    #[default]
    TuckBox,
    LidBox,
    PillowBox,
    GableBox,
    HingedBox,
    Envelope,
    Card,
    Tags,
    Topper,
    DeckBox,
    Dividers,
    Counters,
    Jigsaw,
    QrCode,
    Barcode,
    Monogram,
    Dice,
    Cone,
    PopUp,
    ShadowBox,
    Papercraft,
    QuiltBlock,
    LifeCounter,
}

impl Which {
    pub const ALL: [Which; 23] = [
        Which::TuckBox,
        Which::LidBox,
        Which::PillowBox,
        Which::GableBox,
        Which::HingedBox,
        Which::Envelope,
        Which::Card,
        Which::Tags,
        Which::Topper,
        Which::DeckBox,
        Which::Dividers,
        Which::Counters,
        Which::Jigsaw,
        Which::QrCode,
        Which::Barcode,
        Which::Monogram,
        Which::Dice,
        Which::Cone,
        Which::PopUp,
        Which::ShadowBox,
        Which::Papercraft,
        Which::QuiltBlock,
        Which::LifeCounter,
    ];

    /// Whether it always prints, then cuts, laid out on a page: see [`Templates::make_on`].
    /// A QR code or barcode prints when it's set to: see [`Templates::prints`].
    pub fn prints(self) -> bool {
        matches!(self, Which::Dividers | Which::Counters | Which::LifeCounter)
    }

    pub fn label(self) -> &'static str {
        match self {
            Which::TuckBox => "Tuck box",
            Which::LidBox => "Box with a lid",
            Which::PillowBox => "Pillow box",
            Which::GableBox => "Gable box",
            Which::HingedBox => "Box with a hinged lid",
            Which::Envelope => "Envelope",
            Which::Card => "Folded card",
            Which::Tags => "Gift tags",
            Which::Topper => "Cake topper",
            Which::DeckBox => "Deck box",
            Which::Dividers => "Card dividers",
            Which::Counters => "Counters and tokens",
            Which::Jigsaw => "Jigsaw puzzle",
            Which::QrCode => "QR code",
            Which::Barcode => "Barcode",
            Which::Monogram => "Monogram",
            Which::Dice => "Paper dice",
            Which::Cone => "Cone or cylinder",
            Which::PopUp => "Pop-up card",
            Which::ShadowBox => "Shadow box",
            Which::Papercraft => "Papercraft from a 3D model",
            Which::QuiltBlock => "Quilt block",
            Which::LifeCounter => "Life counter",
        }
    }

    /// What it is and how it goes together, in a sentence or two.
    pub fn about(self) -> &'static str {
        match self {
            Which::TuckBox => {
                "Measured inside. Glue the tab down the side, then tuck the lid in at each end over the small flaps; it opens again the same way."
            }
            Which::LidBox => {
                "Measured inside. A box and a lid a little bigger, to slip over it: fold up the walls and glue each corner tab inside the wall beside it."
            }
            Which::PillowBox => {
                "Measured closed: its width from side to side, its length from end to end at its corners, and its depth in the middle. Glue the tab inside the far edge, then fold the curved flaps in at each end, one over the other; it opens again the same way."
            }
            Which::GableBox => {
                "Measured inside, its walls up to where the roof starts. Glue the tab inside the far side; fold in the bottom's small flaps, then the back's, glue it and fold the front's over it. Fold the flaps on the ends in under the roof and bring the handles together, held with a ribbon through the hole, or glued to close it for good."
            }
            Which::HingedBox => {
                "Measured inside. Glue the tab inside the far side; fold in the bottom's small flaps, then the back's, glue it and fold the front's over it. Close it by folding in the small flaps at the top and tucking the lid's flap in behind the front; it opens again the same way."
            }
            Which::Envelope => {
                "For a card of this size, with room to slide it in. Fold in the sides, glue the bottom flap over them, and close it with the top flap."
            }
            Which::Card => "The size folded. Cut from one piece, with the fold scored down the middle.",
            Which::Tags => "Each with a hole for the string, laid out in rows across the material.",
            Which::Topper => {
                "The words on a bar, with stakes to push into the cake. Letters that touch the bar are joined to it; a font with heavy letters holds up best."
            }
            Which::DeckBox => {
                "Sized for the cards, how many there are and the sleeves they're in, with a little room so the deck slides in and out. It folds and glues like the tuck box, or the box with a lid."
            }
            Which::Dividers => {
                "To sort cards in a box: each the size of a sleeved card, with a tab on top, the tabs stepping across so they don't hide each other. A label a line; one that names a colour (White, Blue, Black, Red, Green, Multicolour or Colourless) prints in it. They print, then cut."
            }
            Which::Counters => {
                "To punch out and put on cards: each a plain colour with its name in words, as big as fits, as many of each as you like. They print, then cut."
            }
            Which::Jigsaw => {
                "Pieces with round tabs, cut as lines across and down and a border round them, so no edge is cut twice. With a picture selected it covers the picture, which prints, and the pieces are cut where it printed. Cut it from heavy card stock, or chipboard with the Kraft blade."
            }
            Which::QrCode => {
                "Text or a link, for a phone to read. Printed, it prints black and is cut round the clear border a reader needs. Cut from vinyl, the squares that touch are joined, and you weed out the rest."
            }
            Which::Barcode => {
                "Code 128 for any text, or EAN-13 for a 13-digit number, with the words under it if you like. Printed, it prints black and is cut round its clear border; cut from vinyl, you weed out the spaces."
            }
            Which::Monogram => {
                "One to three initials: first name, surname, middle name, the surname's in the middle and bigger when there are three. Alone, in a frame, or one big letter split by a band with a word in it. Welded, it cuts as one piece."
            }
            Which::Dice => {
                "A die laid flat, to cut out and fold, with a glue tab on one of each pair of edges that meet. Opposite faces add up to one more than the sides; a d10 is numbered 0 to 9, and a d4 at its corners, the number at the top being the roll. Fold every scored line with the numbers outside, then glue the tabs inside, the last face closing over them."
            }
            Which::Cone => {
                "The side of a lampshade, a party hat, a cup sleeve or a tube, unrolled flat, its arcs as long as the circles round its top and bottom. Diameters are across the outside. Too big for the material, it comes in pieces that join in a ring."
            }
            Which::PopUp => {
                "A card that stands open at a right angle, its pop-ups cut and scored across the fold: boxes, V-folds, and the picture or shape selected standing on a box. They're spaced evenly along the fold, in order. A box's height is how high its top stands, and its depth how far it stands out from the back; a V-fold's reach is how far its slit goes each side of the fold."
            }
            Which::ShadowBox => {
                "The picture selected in layers of card to stack in a box, spacers between them: it's split by how dark it is, the back layer whole and each one in front keeping only what's nearer. Each layer has a frame round it, and what isn't joined to the frame is joined by a bridge, so nothing falls out."
            }
            Which::Papercraft => {
                "An OBJ or STL model unfolded into flat pieces: fold along the scored lines, mountain folds away from you with the print outside and valley folds towards you, and glue each tab under the edge with the same number."
            }
            Which::QuiltBlock => {
                "Its pieces to cut from fabric with the rotary blade, each with the seam allowance round it, in the colour of its fabric. Sew them with that allowance and the block comes out the size it's made at."
            }
            Which::LifeCounter => {
                "A spin-down dial: the numbers round the edge of the back disc, and a window in the front disc that shows one at a time. Join the two through their middles with a brad, and turn the back disc by its edge. They print, then cut."
            }
        }
    }
}

/// The inside of a box, in millimetres: width, depth and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxSize {
    pub w: f64,
    pub d: f64,
    pub h: f64,
}

/// The flap an envelope closes with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flap {
    #[default]
    Pointed,
    Rounded,
    Straight,
}

impl Flap {
    pub const ALL: [Flap; 3] = [Flap::Pointed, Flap::Rounded, Flap::Straight];

    pub fn label(self) -> &'static str {
        match self {
            Flap::Pointed => "Pointed",
            Flap::Rounded => "Rounded",
            Flap::Straight => "Straight",
        }
    }
}

/// Where a card folds: down the left side, like a book, or along the top, like a tent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fold {
    #[default]
    Side,
    Top,
}

impl Fold {
    pub const ALL: [Fold; 2] = [Fold::Side, Fold::Top];

    pub fn label(self) -> &'static str {
        match self {
            Fold::Side => "At the side",
            Fold::Top => "At the top",
        }
    }
}

/// A gift tag's top corners.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TagShape {
    #[default]
    Clipped,
    Rounded,
}

impl TagShape {
    pub const ALL: [TagShape; 2] = [TagShape::Clipped, TagShape::Rounded];

    pub fn label(self) -> &'static str {
        match self {
            TagShape::Clipped => "Clipped corners",
            TagShape::Rounded => "Rounded corners",
        }
    }
}

/// What each template is made to, kept while switching between them. Lengths in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Templates {
    pub which: Which,
    /// The tuck box, inside.
    pub tuck: BoxSize,
    /// The box with a lid, inside, and how deep the lid is.
    pub lidded: BoxSize,
    pub lid: f64,
    /// The pillow box, closed.
    pub pillow: Pillow,
    /// The gable box, inside, and its handle.
    pub gable: Gable,
    /// The box with a hinged lid, inside.
    pub hinged: BoxSize,
    /// The card the envelope is for, and the flap it closes with.
    pub envelope: (f64, f64),
    pub flap: Flap,
    /// The folded card's size folded, where it folds, and how round its corners are.
    pub card: (f64, f64),
    pub fold: Fold,
    pub corner: f64,
    /// Each tag's size, the hole for its string (none when 0), its corners, and how many.
    pub tag: (f64, f64),
    pub hole: f64,
    pub tag_shape: TagShape,
    pub tags: u32,
    /// The cake topper's words, their font, how wide it is, and how far its stakes reach
    /// below the bar.
    pub words: String,
    pub font: String,
    pub topper_w: f64,
    pub stake: f64,
    /// The deck a deck box is for, which card dividers are the size of too.
    pub deck: games::Deck,
    /// What a deck box prints on its outside, if it prints.
    pub face: super::deck_box::DeckFace,
    /// Card dividers' labels and tabs.
    pub dividers: games::Dividers,
    /// Counters and tokens: how many of each, and their size.
    pub counters: games::Counters,
    /// A jigsaw puzzle's size, its pieces and their tabs.
    pub jigsaw: Jigsaw,
    /// What a QR code or barcode says, how big it is, and whether it prints or is cut.
    pub codes: Codes,
    /// A monogram's initials, font and style.
    pub monogram: Monogram,
    /// Paper dice: which, how big, and how they're numbered.
    pub dice: Dice,
    /// A cone or cylinder to unroll, and how its ends join.
    pub rolled: Rolled,
    /// A pop-up card: its size, its pop-ups and its cover.
    pub popup: PopUpCard,
    /// A shadow box: its size, its layers, frames and spacers.
    pub shadow: ShadowBox,
    /// The model to unfold, how big, and how its numbers go on.
    pub papercraft: Papercraft,
    /// The quilt block, its size, seam allowance and fabrics.
    pub quilt: Quilt,
    /// The life counter's numbers, size and colours.
    pub dial: Dial,
}

impl Default for Templates {
    fn default() -> Self {
        Self {
            which: Which::TuckBox,
            tuck: BoxSize { w: 60.0, d: 40.0, h: 90.0 },
            lidded: BoxSize { w: 70.0, d: 70.0, h: 40.0 },
            lid: 15.0,
            pillow: Pillow::default(),
            gable: Gable::default(),
            hinged: BoxSize { w: 70.0, d: 50.0, h: 40.0 },
            envelope: (107.95, 139.7),
            flap: Flap::Pointed,
            card: (107.95, 139.7),
            fold: Fold::Side,
            corner: 0.0,
            tag: (50.0, 80.0),
            hole: 5.0,
            tag_shape: TagShape::Clipped,
            tags: 1,
            words: "Congrats".to_owned(),
            font: text::FALLBACK.to_owned(),
            topper_w: 150.0,
            stake: 80.0,
            deck: games::Deck::default(),
            face: super::deck_box::DeckFace::default(),
            dividers: games::Dividers::default(),
            counters: games::Counters::default(),
            jigsaw: Jigsaw::default(),
            codes: Codes::default(),
            monogram: Monogram::default(),
            dice: Dice::default(),
            rolled: Rolled::default(),
            popup: PopUpCard::default(),
            shadow: ShadowBox::default(),
            papercraft: Papercraft::default(),
            quilt: Quilt::default(),
            dial: Dial::default(),
        }
    }
}

impl Templates {
    /// The template chosen, made: each part its outline (holes and all) and its folds,
    /// placed from the top-left of the whole. Tags are laid out in rows as wide as
    /// `material_w` takes, and a deck box is turned to fit it if it can be. Templates that
    /// print are laid out in rows across it here; [`Templates::make_on`] lays them out on a
    /// page.
    pub fn make(&self, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
        Ok(match self.which {
            Which::TuckBox => vec![tuck_box(&self.tuck)?],
            Which::LidBox => lid_box(&self.lidded, self.lid)?,
            Which::PillowBox => vec![gift_box::pillow_box(&self.pillow)?],
            Which::GableBox => vec![gift_box::gable_box(&self.gable)?],
            Which::HingedBox => vec![gift_box::hinged_box(&self.hinged)?],
            Which::Envelope => vec![envelope(self.envelope, self.flap)?],
            Which::Card => vec![card(self.card, self.fold, self.corner)?],
            Which::Tags => tags(self.tag, self.hole, self.tag_shape, self.tags, material_w)?,
            Which::Topper => vec![topper(&self.words, &self.font, self.topper_w, self.stake)?],
            Which::DeckBox => games::deck_box(&self.deck, material_w)?,
            Which::Jigsaw => vec![jigsaw::make(&self.jigsaw)?],
            Which::Monogram => vec![monogram::make(&self.monogram)?],
            Which::Cone => rolled::make(&self.rolled)?.parts,
            Which::PopUp => popup::make(&self.popup)?,
            Which::ShadowBox => shadow::make(&self.shadow, material_w)?,
            Which::Dice if !self.prints() => dice::on_sheet(&self.dice, &games::Sheet::across(material_w))?.parts(),
            Which::QuiltBlock => sewing::quilt(&self.quilt, material_w)?,
            Which::QrCode if !self.prints() => vec![codes::make(&self.codes, Code::Qr)?],
            Which::Barcode if !self.prints() => vec![codes::make(&self.codes, Code::Bar)?],
            Which::Dividers | Which::Counters | Which::QrCode | Which::Barcode | Which::Dice | Which::Papercraft | Which::LifeCounter => {
                self.make_on(&games::Sheet::across(material_w))?.parts()
            }
        })
    }

    /// Whether the template chosen prints, then cuts, laid out on a page: card dividers and
    /// counters always do, a deck box does when its front is printed, a QR code or barcode
    /// when it's printed rather than cut from vinyl, and dice or papercraft when their numbers
    /// are printed. See [`Templates::make_on`].
    pub fn prints(&self) -> bool {
        self.which.prints()
            || (self.which == Which::DeckBox && self.face.print)
            || (matches!(self.which, Which::QrCode | Which::Barcode) && self.codes.finish == Finish::Print)
            || (self.which == Which::Dice && self.dice.numbers == dice::Numbers::Printed)
            || (self.which == Which::Papercraft && self.papercraft.numbers == papercraft::Numbers::Printed)
    }
}

/// How big the parts are all together.
pub fn bounds(parts: &[Vec<Shape>]) -> Option<Bounds> {
    geom::union_all(parts.iter().flatten().filter_map(Shape::bounds))
}

/// How many pieces of a shape aren't joined to the biggest, and so come loose when it's cut:
/// the dot of an i on a cake topper, say.
pub fn loose_pieces(shape: &Shape) -> usize {
    let signed: Vec<f64> = boolean::area(shape).iter().map(|c| twice_area(c)).collect();
    // Outer loops all go the same way round, holes the other: the biggest loop is an outer one.
    let Some(outer) = signed.iter().copied().max_by(|a, b| a.abs().total_cmp(&b.abs())) else { return 0 };
    signed.iter().filter(|a| a.signum() == outer.signum()).count().saturating_sub(1)
}

fn twice_area(c: &[[f64; 2]]) -> f64 {
    c.iter().zip(c.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

impl Design {
    /// Add a template's parts in the middle of the material (from its top-left corner when
    /// they're bigger), each part grouped, all in one colour but what a pen draws, which keeps
    /// its ink. Returns their ids.
    pub fn add_template(&mut self, parts: Vec<Vec<Shape>>) -> Vec<u64> {
        self.put_template(parts, true)
    }

    /// Add a template's parts as [`Design::add_template`] does, but each in its own colour:
    /// quilt pieces, each the colour of the fabric it's cut from.
    pub fn add_pieces(&mut self, parts: Vec<Vec<Shape>>) -> Vec<u64> {
        self.put_template(parts, false)
    }

    fn put_template(&mut self, parts: Vec<Vec<Shape>>, one_colour: bool) -> Vec<u64> {
        let Some(b) = bounds(&parts) else { return Vec::new() };
        let (mx, my) = self.middle();
        let dx = if b.w() <= self.material.w { mx - b.center().0 } else { -b.x0 };
        let dy = if b.h() <= self.material.h { my - b.center().1 } else { -b.y0 };
        let mut colour = None;
        let mut out = Vec::new();
        for part in parts {
            let mut ids = Vec::new();
            for mut s in part {
                s.x += dx;
                s.y += dy;
                // A line for the pen in an ink of its own keeps it.
                let inked = s.op == Op::Draw && s.colour != super::COLOURS[0];
                let id = self.add(s);
                // The first takes the next colour, and the rest take the same.
                match colour {
                    _ if !one_colour => {}
                    None => colour = self.get(id).map(|s| s.colour),
                    Some(c) => {
                        if let Some(s) = self.get_mut(id)
                            && !inked
                        {
                            s.colour = c;
                        }
                    }
                }
                ids.push(id);
            }
            if ids.len() > 1 {
                self.group(&ids);
            }
            out.extend(ids);
        }
        out
    }
}

/// A closed outline through the points.
fn outline(pts: &[Point]) -> Vec<El> {
    let mut d: Vec<El> = pts.iter().enumerate().map(|(i, &p)| if i == 0 { El::Move(p) } else { El::Line(p) }).collect();
    d.push(El::Close);
    d
}

/// A shape to cut round the points.
pub(super) fn cut(name: &str, pts: &[Point]) -> Shape {
    Shape::from_path(&outline(pts), name)
}

/// Fold lines, one shape for all of them, scored.
pub(super) fn folds(name: &str, lines: &[(Point, Point)]) -> Shape {
    let d: Vec<El> = lines.iter().flat_map(|&(a, b)| [El::Move(a), El::Line(b)]).collect();
    Shape { op: Op::Score, ..Shape::from_path(&d, name) }
}

/// Part of a circle round `c` from `a0` to `a1` degrees (y down, so 90° is straight down): the
/// points after the one at `a0`.
pub(super) fn arc(c: Point, r: f64, a0: f64, a1: f64) -> Vec<Point> {
    const STEPS: u32 = 8;
    (1..=STEPS)
        .map(|i| {
            let a = (a0 + (a1 - a0) * f64::from(i) / f64::from(STEPS)).to_radians();
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

pub(super) fn too_small(what: &str, sizes: &[f64]) -> Result<(), String> {
    if sizes.iter().any(|&s| s.is_nan() || s < MIN_MM) {
        return Err(format!("{what} needs to be at least {MIN_MM} mm each way."));
    }
    Ok(())
}

/// A reverse tuck end box: four walls in a row with a glue tab down the side, a lid with a
/// tongue at the top of the back and at the bottom of the front, and dust flaps on the sides.
pub(super) fn tuck_box(b: &BoxSize) -> Result<Vec<Shape>, String> {
    let net = tuck_net(b)?;
    Ok(vec![cut("Tuck box", &net.outline), folds("Tuck box folds", &net.folds)])
}

/// A tuck box laid flat: the outline round it, its folds, and where its walls are across,
/// from the glue tab's fold: the front, a side, the back and the other side, the tops of the
/// walls at 0 and their bottoms at the box's height. The glue tab is `tab` wide, narrowing
/// by `taper` at each end.
pub(super) struct TuckNet {
    pub outline: Vec<Point>,
    pub folds: Vec<(Point, Point)>,
    pub walls: [f64; 5],
    pub tab: f64,
    pub taper: f64,
}

pub(super) fn tuck_net(b: &BoxSize) -> Result<TuckNet, String> {
    let BoxSize { w, d, h } = *b;
    too_small("A box", &[w, d, h])?;
    // The glue tab, the dust flaps, the tongue that tucks in, and how much narrower it is
    // than its lid so it slides in.
    let tab = (d * 0.6).clamp(8.0, 15.0);
    let taper = (tab * 0.8).min(h / 4.0);
    let dust = (w * 0.4).min(d).min(25.0);
    let slant = (dust * 0.35).min(d * 0.3);
    let tongue = (d * 0.6).clamp(6.0, 18.0);
    let inset = 1.0;
    let r = (tongue * 0.5).min(w / 2.0 - inset - 0.5);
    // The walls: the front, a side, the back and the other side.
    let (x0, x1, x2, x3, x4) = (tab, tab + w, tab + w + d, tab + 2.0 * w + d, tab + 2.0 * w + 2.0 * d);
    let mut pts = vec![(x0, 0.0), (x1, 0.0), (x1 + slant, -dust), (x2 - slant, -dust), (x2, 0.0)];
    // The lid on the back, with its tongue.
    pts.extend([(x2, -d), (x2 + inset, -d), (x2 + inset, -d - tongue + r)]);
    pts.extend(arc((x2 + inset + r, -d - tongue + r), r, 180.0, 270.0));
    pts.push((x3 - inset - r, -d - tongue));
    pts.extend(arc((x3 - inset - r, -d - tongue + r), r, 270.0, 360.0));
    pts.extend([(x3 - inset, -d), (x3, -d), (x3, 0.0), (x3 + slant, -dust), (x4 - slant, -dust), (x4, 0.0)]);
    // Down the far side, and back along the bottom.
    pts.extend([(x4, h), (x4 - slant, h + dust), (x3 + slant, h + dust), (x3, h), (x2, h), (x2 - slant, h + dust), (x1 + slant, h + dust)]);
    // The lid on the front, with its tongue.
    pts.extend([(x1, h), (x1, h + d), (x1 - inset, h + d), (x1 - inset, h + d + tongue - r)]);
    pts.extend(arc((x1 - inset - r, h + d + tongue - r), r, 0.0, 90.0));
    pts.push((x0 + inset + r, h + d + tongue));
    pts.extend(arc((x0 + inset + r, h + d + tongue - r), r, 90.0, 180.0));
    // The glue tab.
    pts.extend([(x0 + inset, h + d), (x0, h + d), (x0, h), (0.0, h - taper), (0.0, taper)]);
    let lines = [
        ((x0, 0.0), (x0, h)),
        ((x1, 0.0), (x1, h)),
        ((x2, 0.0), (x2, h)),
        ((x3, 0.0), (x3, h)),
        ((x1, 0.0), (x4, 0.0)),
        ((x2 + inset, -d), (x3 - inset, -d)),
        ((x0, h), (x2, h)),
        ((x3, h), (x4, h)),
        ((x0 + inset, h + d), (x1 - inset, h + d)),
    ];
    Ok(TuckNet { outline: pts, folds: lines.to_vec(), walls: [x0, x1, x2, x3, x4], tab, taper })
}

/// A box with no top: the base, a wall on each side of it, and a glue tab at each end of the
/// front and back walls to hold the corners. `name` and its folds.
fn tray(w: f64, d: f64, h: f64, name: &str) -> Vec<Shape> {
    let tab = (h * 0.7).min(12.0);
    let taper = (tab * 0.6).min(h * 0.25);
    let (r, b) = (h + w, h + d);
    let pts = [
        (h, 0.0),
        (r, 0.0),
        (r + tab, taper),
        (r + tab, h - taper),
        (r, h),
        (r + h, h),
        (r + h, b),
        (r, b),
        (r + tab, b + taper),
        (r + tab, b + h - taper),
        (r, b + h),
        (h, b + h),
        (h - tab, b + h - taper),
        (h - tab, b + taper),
        (h, b),
        (0.0, b),
        (0.0, h),
        (h, h),
        (h - tab, h - taper),
        (h - tab, taper),
    ];
    let lines = [((h, 0.0), (h, b + h)), ((r, 0.0), (r, b + h)), ((h, h), (r, h)), ((h, b), (r, b))];
    vec![cut(name, &pts), folds(&format!("{name} folds"), &lines)]
}

/// A box and its lid, side by side, each a part of its own so they can be nested apart.
pub(super) fn lid_box(b: &BoxSize, lid: f64) -> Result<Vec<Vec<Shape>>, String> {
    too_small("A box", &[b.w, b.d, b.h])?;
    if lid.is_nan() || lid < 5.0 {
        return Err("The lid needs to be at least 5 mm deep.".into());
    }
    let base = tray(b.w, b.d, b.h, "Box");
    let play = 2.0 * LID_PLAY_MM;
    let beside = 2.0 * b.h + b.w + GAP_MM;
    let top = tray(b.w + play, b.d + play, lid, "Lid")
        .into_iter()
        .map(|mut s| {
            s.x += beside;
            s
        })
        .collect();
    Ok(vec![base, top])
}

/// An envelope for a card `w` × `h`: the front a little bigger than the card, side flaps,
/// a bottom flap glued over them, and a flap to close it.
fn envelope((w, h): (f64, f64), flap: Flap) -> Result<Vec<Shape>, String> {
    too_small("The card", &[w, h])?;
    // Landscape, closing along the long side.
    let (ew, eh) = (w.max(h) + 2.0 * EASE_MM, w.min(h) + 2.0 * EASE_MM);
    let side = ew * 0.25;
    let side_taper = (side * 0.6).min(eh * 0.3);
    let bottom = eh * 0.62;
    let bottom_taper = (bottom * 0.6).min(ew * 0.3);
    let top = eh * 0.48;
    let mut pts = vec![(0.0, 0.0)];
    match flap {
        Flap::Pointed => pts.push((ew / 2.0, -top)),
        Flap::Straight => {
            let t = (top * 0.7).min(ew * 0.3);
            pts.extend([(t, -top), (ew - t, -top)]);
        }
        Flap::Rounded => {
            const STEPS: u32 = 24;
            pts.extend((1..STEPS).map(|i| {
                let a = PI + PI * f64::from(i) / f64::from(STEPS);
                (ew / 2.0 + ew / 2.0 * a.cos(), top * a.sin())
            }));
        }
    }
    pts.extend([
        (ew, 0.0),
        (ew + side, side_taper),
        (ew + side, eh - side_taper),
        (ew, eh),
        (ew - bottom_taper, eh + bottom),
        (bottom_taper, eh + bottom),
        (0.0, eh),
        (-side, eh - side_taper),
        (-side, side_taper),
    ]);
    // The folds go all the way round the front, in one go.
    let front = Shape { op: Op::Score, ..Shape::from_path(&outline(&[(0.0, 0.0), (ew, 0.0), (ew, eh), (0.0, eh)]), "Envelope folds") };
    Ok(vec![cut("Envelope", &pts), front])
}

/// A card `w` × `h` folded, cut as one piece twice as wide (or tall), the fold between.
fn card((w, h): (f64, f64), fold: Fold, corner: f64) -> Result<Vec<Shape>, String> {
    too_small("A card", &[w, h])?;
    let (cw, ch, line) = match fold {
        Fold::Side => (2.0 * w, h, ((w, 0.0), (w, h))),
        Fold::Top => (w, 2.0 * h, ((0.0, h), (w, h))),
    };
    let corner = corner.clamp(0.0, w.min(h) / 2.0);
    let card = Shape { name: "Card".to_owned(), ..Shape::new(Kind::Rect { w: cw, h: ch, corner }, (cw / 2.0, ch / 2.0)) };
    Ok(vec![card, folds("Card fold", &[line])])
}

/// `count` gift tags `w` × `h`, in rows as wide as the material, each with a hole for its
/// string cut out of it.
fn tags((w, h): (f64, f64), hole: f64, shape: TagShape, count: u32, material_w: f64) -> Result<Vec<Vec<Shape>>, String> {
    too_small("A tag", &[w, h])?;
    if hole > w / 2.0 {
        return Err("The hole needs to be less than half as wide as the tag.".into());
    }
    let clip = (w * 0.22).min(h * 0.3);
    let hole_y = (w * 0.15).max(hole / 2.0 + 3.0);
    let one = || {
        let tag = match shape {
            TagShape::Clipped => cut("Gift tag", &[(clip, 0.0), (w - clip, 0.0), (w, clip), (w, h), (0.0, h), (0.0, clip)]),
            TagShape::Rounded => Shape { name: "Gift tag".to_owned(), ..Shape::new(Kind::Rect { w, h, corner: w * 0.12 }, (w / 2.0, h / 2.0)) },
        };
        if hole <= 0.0 {
            return vec![tag];
        }
        // One outline with the hole in it, so the hole shows as one.
        let mut d = tag.world();
        d.extend(Shape::new(Kind::Ellipse { w: hole, h: hole }, (w / 2.0, hole_y)).world());
        vec![Shape::from_path(&d, "Gift tag")]
    };
    let across = ((material_w + GAP_MM) / (w + GAP_MM)).floor().max(1.0) as u32;
    Ok((0..count.clamp(1, 50))
        .map(|n| {
            let (col, row) = (f64::from(n % across), f64::from(n / across));
            one()
                .into_iter()
                .map(|mut s| {
                    s.x += col * (w + GAP_MM);
                    s.y += row * (h + GAP_MM);
                    s
                })
                .collect()
        })
        .collect())
}

/// Letters that hang below the line the others sit on.
const DESCENDERS: &str = "gjpqyQ,;()[]{}";

/// The words `width` wide, joined to a bar along the line they sit on, with stakes reaching
/// `stake` below it: welded into one outline.
fn topper(words: &str, font: &str, width: f64, stake: f64) -> Result<Vec<Shape>, String> {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return Err("Type the words for the cake topper.".into());
    }
    if width.is_nan() || width < 30.0 {
        return Err("A cake topper needs to be at least 30 mm wide.".into());
    }
    let mut t = Text { font: font.to_owned(), bold: text::styles(font).0, ..Text::new(&words) };
    let first = t.laid();
    if first.single_line {
        return Err(format!("{font} is a single-line font, for drawing with a pen. Choose one with letters to cut round."));
    }
    let nothing = || "There's nothing to cut in those words.".to_owned();
    if first.size.0.is_nan() || first.size.0 <= 0.0 {
        return Err(nothing());
    }
    t.size *= width / first.size.0;
    let laid = t.laid();
    let ink = |d: &[El]| Bounds::of_polys(&geom::flatten(d, geom::TOLERANCE_MM));
    let all = ink(&laid.outline()).ok_or_else(nothing)?;
    // The line the letters sit on: where most of them end, leaving out those that hang below.
    let feet = |hanging: bool| -> Vec<f64> {
        laid.letters
            .iter()
            .filter(|l| hanging || !l.text.chars().any(|c| DESCENDERS.contains(c)))
            .filter_map(|l| ink(&l.outline).map(|b| b.y1))
            .collect()
    };
    let mut sit = feet(false);
    if sit.is_empty() {
        sit = feet(true);
    }
    sit.sort_by(f64::total_cmp);
    let baseline = sit.get(sit.len() / 2).copied().ok_or_else(nothing)?;
    // The bar overlaps the foot of each letter, so the letters are joined to it.
    let bar = ((baseline - all.y0) * 0.15).clamp(3.0, 8.0);
    let (top, foot) = (baseline - bar * 0.4, baseline + bar * 0.6);
    let middle = (top + foot) / 2.0;
    let bar_shape = Shape::new(Kind::Rect { w: all.w(), h: bar, corner: bar / 2.0 }, (all.center().0, middle));
    // A stake a quarter of the way in from each end, or one in the middle of a small topper.
    let s = (bar * 1.4).clamp(5.0, 10.0);
    let end = foot + stake.max(20.0);
    let tip = s * 1.2;
    let xs = if all.w() >= 60.0 { vec![all.x0 + all.w() * 0.25, all.x0 + all.w() * 0.75] } else { vec![all.center().0] };
    let stakes: Vec<Shape> = xs
        .iter()
        .map(|&x| cut("Stake", &[(x - s / 2.0, middle), (x + s / 2.0, middle), (x + s / 2.0, end - tip), (x, end), (x - s / 2.0, end - tip)]))
        .collect();
    let letters = Shape::new(Kind::Text(t), (0.0, 0.0));
    let areas: Vec<Area> = [&letters, &bar_shape].into_iter().chain(&stakes).map(boolean::area).collect();
    let welded = boolean::union(&areas);
    if welded.is_empty() {
        return Err(nothing());
    }
    Ok(vec![Shape::from_path(&boolean::path(&welded), "Cake topper")])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::Material;
    use crate::design::cut::{self, Step};

    fn made(t: &Templates) -> Vec<Vec<Shape>> {
        t.make(304.8).unwrap()
    }

    fn size(parts: &[Vec<Shape>]) -> (f64, f64) {
        let b = bounds(parts).unwrap();
        (b.w(), b.h())
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_tuck_box_is_cut_round_with_its_folds_scored() {
        let t = Templates::default();
        let parts = made(&t);
        assert_eq!(parts.len(), 1);
        let [outline, folds] = parts[0].as_slice() else { panic!("{:?}", parts[0]) };
        assert_eq!((outline.op, folds.op), (Op::Cut, Op::Score));
        assert!(outline.is_closed());
        // The tab (15 mm at most), two fronts and two sides; the walls, and a lid and tongue
        // above and below.
        let (w, h) = size(&parts);
        assert!(near(w, 15.0 + 2.0 * 60.0 + 2.0 * 40.0), "{w}");
        assert!(near(h, 90.0 + 2.0 * (40.0 + 18.0)), "{h}");
        // The walls fold where they meet, and the lids where they meet the walls.
        let lines = folds.polys();
        assert_eq!(lines.len(), 9);
        assert!(lines.iter().all(|p| !p.closed));
        let tall = lines.iter().filter(|p| p.pts.len() == 2 && near((p.pts[1].1 - p.pts[0].1).abs(), 90.0)).count();
        assert_eq!(tall, 4, "four folds between the walls and the tab");
        assert_eq!(too_small("A box", &[60.0, 10.0, 90.0]).unwrap_err(), "A box needs to be at least 15 mm each way.");
        assert!(Templates { tuck: BoxSize { w: f64::NAN, d: 40.0, h: 90.0 }, ..t }.make(304.8).is_err());
    }

    #[test]
    fn a_box_with_a_lid_is_two_parts_the_lid_a_little_bigger() {
        let t = Templates { which: Which::LidBox, ..Templates::default() };
        let parts = made(&t);
        assert_eq!(parts.len(), 2);
        let (b, l) = (bounds(&parts[..1]).unwrap(), bounds(&parts[1..]).unwrap());
        // The box: its base with a wall each side; the lid: 2 mm bigger, its walls 15 mm.
        assert!(near(b.w(), 2.0 * 40.0 + 70.0) && near(b.h(), 2.0 * 40.0 + 70.0));
        assert!(near(l.w(), 2.0 * 15.0 + 72.0) && near(l.h(), 2.0 * 15.0 + 72.0));
        assert!(l.x0 >= b.x1 + GAP_MM - 0.01, "side by side, apart");
        assert_eq!(parts[1][0].name, "Lid");
        assert!(Templates { lid: 2.0, ..t }.make(304.8).is_err());
    }

    #[test]
    fn an_envelope_fits_its_card_with_room_to_spare() {
        for flap in Flap::ALL {
            let t = Templates { which: Which::Envelope, flap, ..Templates::default() };
            let parts = made(&t);
            let [outline, front] = parts[0].as_slice() else { panic!() };
            // The front is the card turned landscape, 6 mm bigger each way.
            let fb = front.bounds().unwrap();
            assert!(near(fb.w(), 139.7 + 6.0) && near(fb.h(), 107.95 + 6.0), "{fb:?}");
            assert!(front.polys()[0].closed && front.op == Op::Score);
            // The flaps reach out round it, and the top and bottom flaps overlap.
            let ob = outline.bounds().unwrap();
            assert!(near(ob.w(), fb.w() * 1.5), "{flap:?}: {ob:?}");
            assert!(near(ob.h(), fb.h() * (1.0 + 0.62 + 0.48)), "{flap:?}: {ob:?}");
        }
    }

    #[test]
    fn a_folded_card_folds_down_the_middle() {
        let t = Templates { which: Which::Card, corner: 5.0, ..Templates::default() };
        let parts = made(&t);
        assert!(near(size(&parts).0, 2.0 * 107.95) && near(size(&parts).1, 139.7));
        assert!(matches!(parts[0][0].kind, Kind::Rect { corner, .. } if corner == 5.0));
        let fold = parts[0][1].polys();
        assert!(near(fold[0].pts[0].0, 107.95) && near(fold[0].pts[1].0, 107.95));
        let top = made(&Templates { fold: Fold::Top, ..t });
        assert!(near(size(&top).0, 107.95) && near(size(&top).1, 2.0 * 139.7));
    }

    #[test]
    fn gift_tags_come_in_rows_each_with_its_hole() {
        let t = Templates { which: Which::Tags, tags: 7, ..Templates::default() };
        let parts = made(&t);
        assert_eq!(parts.len(), 7);
        // Five 50 mm tags 10 mm apart fit across 12 in; the other two go below.
        let rows: Vec<f64> = parts.iter().map(|p| p[0].bounds().unwrap().y0).collect();
        assert_eq!(rows.iter().filter(|y| near(**y, rows[0])).count(), 5);
        // Each tag is one outline with its hole inside it, near its top.
        assert!(parts.iter().all(|p| p.len() == 1));
        let polys = parts[0][0].polys();
        assert_eq!(polys.len(), 2);
        let (tag, hole) = (Bounds::of_points(&polys[0].pts).unwrap(), Bounds::of_points(&polys[1].pts).unwrap());
        assert!(tag.contains_bounds(&hole) && hole.y0 - tag.y0 < 10.0 && near(hole.x1 - hole.x0, 5.0));
        let plain = made(&Templates { hole: 0.0, tag_shape: TagShape::Rounded, tags: 1, ..t.clone() });
        assert_eq!(plain[0][0].polys().len(), 1);
        assert!(Templates { hole: 30.0, ..t }.make(304.8).is_err());
    }

    #[test]
    fn a_cake_topper_is_its_words_welded_to_a_bar_and_stakes() {
        let t = Templates { which: Which::Topper, words: "Happy  Day\n".into(), ..Templates::default() };
        let parts = made(&t);
        let [topper] = parts[0].as_slice() else { panic!() };
        assert_eq!(topper.name, "Cake topper");
        let b = topper.bounds().unwrap();
        assert!(near(b.w(), 150.0), "as wide as asked: {}", b.w());
        assert!(b.h() > 80.0 + 20.0, "the stakes reach below: {}", b.h());
        // Every letter sits on the bar, so it's one piece: the p's and y's hang below it, and
        // the counters of the a's, p's and so on are holes in it.
        assert_eq!(loose_pieces(topper), 0);
        // An i's dot isn't joined to anything.
        let dotted = made(&Templates { words: "Hi".into(), ..t.clone() });
        assert_eq!(loose_pieces(&dotted[0][0]), 1);
        assert!(Templates { words: "  ".into(), ..t.clone() }.make(304.8).is_err());
        let err = Templates { font: "Hershey Script".into(), ..t.clone() }.make(304.8).unwrap_err();
        assert!(err.contains("single-line"), "{err}");
        assert!(Templates { topper_w: 10.0, ..t }.make(304.8).is_err());
    }

    #[test]
    fn a_template_goes_in_the_middle_grouped_in_one_colour_and_cuts() {
        let mut d = Design::default();
        let t = Templates { which: Which::LidBox, ..Templates::default() };
        let ids = d.add_template(made(&t));
        assert_eq!(ids.len(), 4);
        let shapes: Vec<&Shape> = ids.iter().map(|id| d.get(*id).unwrap()).collect();
        assert!(shapes.iter().all(|s| s.colour == shapes[0].colour));
        // The box and its folds are a group, the lid and its folds another.
        assert!(shapes[0].group.is_some() && shapes[0].group == shapes[1].group);
        assert!(shapes[2].group.is_some() && shapes[2].group == shapes[3].group && shapes[0].group != shapes[2].group);
        let b = d.bounds(&ids).unwrap();
        let (mx, my) = d.middle();
        assert!(near(b.center().0, mx) && near(b.center().1, my));
        // Scored, then cut.
        let steps: Vec<Step> = cut::steps(&d).into_iter().map(|(s, _)| s).collect();
        assert_eq!(steps, [Step::Score, Step::Cut]);
        assert!(cut::job(&d, &crate::cutter::gpgl::CutSettings::default()).is_ok());
        // Too big for the material: from its top-left corner instead, to be moved or nested.
        let mut small = Design { material: Material { w: 215.9, h: 200.0 }, ..Design::default() };
        let ids = small.add_template(made(&Templates { which: Which::Envelope, envelope: (127.0, 177.8), ..Templates::default() }));
        let b = small.bounds(&ids).unwrap();
        assert!(near(b.x0, 0.0) && near(b.y0, 0.0));
        assert!(small.add_template(Vec::new()).is_empty());
    }
}
