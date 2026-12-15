//! Designs of your own: shapes laid out on the cutter's mat, to cut, draw, score or print.
//! A design is part of a project, so it saves, undoes and comes back after a crash the same
//! way the cards do.

pub mod bleed;
pub mod boolean;
pub mod codes;
pub mod contour;
pub mod cut;
pub mod deck_box;
pub mod dial;
pub mod dice;
pub mod export;
pub mod figure;
pub mod flatten;
pub mod freehand;
pub mod games;
pub mod geom;
pub mod gift_box;
pub mod guides;
pub mod hatch;
pub mod import;
pub mod jigsaw;
pub mod layering;
pub mod library;
pub mod list;
pub mod mats;
pub mod mirror;
pub mod monogram;
pub mod nest;
pub mod offset;
pub mod ops;
pub mod pages;
pub mod papercraft;
pub mod pattern;
pub mod pdf_import;
pub mod pen_drawing;
pub mod picture;
pub mod points;
pub mod popup;
pub mod print;
pub mod render;
pub mod repeat;
pub mod rhinestone;
pub mod rolled;
pub mod scan;
pub mod separation;
pub mod sewing;
pub mod shadow;
pub mod stencil;
pub mod sticker;
pub mod symmetry;
pub mod template;
pub mod text;
pub mod tile;
pub mod trace;
pub mod warp;
pub mod weed;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::cutter::gpgl::Mat;
use figure::Figure;
use geom::{Affine, Bounds, El, Point, Poly};
use picture::Picture;
use text::Text;

/// The extension a design is saved with. It's a project like any other inside.
pub const EXTENSION: &str = "mcdesign";
/// The smallest a shape can be made, in millimetres.
pub const MIN_SIZE_MM: f64 = 0.5;
pub const MM_PER_INCH: f64 = 25.4;

/// The colours new shapes take in turn, so each stands apart from the last.
pub const COLOURS: [[u8; 3]; 8] = [
    [0x4F, 0x5B, 0xD5],
    [0xE0, 0x5A, 0x47],
    [0x2E, 0x9E, 0x6B],
    [0xE8, 0xA3, 0x17],
    [0x8E, 0x4F, 0xC2],
    [0x1C, 0x9A, 0xC4],
    [0xD6, 0x4F, 0x9A],
    [0x5C, 0x6B, 0x73],
];

/// What the cutter does with a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// Cut along the outline.
    #[default]
    Cut,
    /// Press a fold line along the outline, without cutting through.
    Score,
    /// Draw the outline with a pen.
    Draw,
    /// Cut along the outline in dashes `cut` mm long, leaving `gap` mm uncut between them.
    Perforate { cut: f64, gap: f64 },
}

/// The outline a shape has before it's moved, turned or stretched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Rect {
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        corner: f64,
    },
    Ellipse {
        w: f64,
        h: f64,
    },
    Polygon {
        w: f64,
        h: f64,
        sides: u32,
    },
    Star {
        w: f64,
        h: f64,
        points: u32,
        /// How far out the inner corners are, 0–1.
        inner: f64,
    },
    Heart {
        w: f64,
        h: f64,
    },
    /// A straight line across, such as a fold to score.
    Line {
        length: f64,
    },
    /// Any outline, centred on the origin.
    Path {
        #[serde(with = "geom::svg_data")]
        d: Vec<El>,
    },
    /// Words in a font.
    Text(Text),
    /// A photo or drawing, to print rather than cut.
    Image(Picture),
    /// A shape from the library that keeps its settings.
    Figure(Figure),
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

impl Kind {
    /// The outline, centred on the origin.
    pub fn outline(&self) -> Vec<El> {
        match self {
            Kind::Rect { w, h, corner } => geom::rect(*w, *h, *corner),
            Kind::Ellipse { w, h } => geom::ellipse(*w, *h),
            Kind::Polygon { w, h, sides } => geom::polygon(*w, *h, *sides),
            Kind::Star { w, h, points, inner } => geom::star(*w, *h, *points, *inner),
            Kind::Heart { w, h } => geom::heart(*w, *h),
            Kind::Line { length } => vec![El::Move((-length / 2.0, 0.0)), El::Line((length / 2.0, 0.0))],
            Kind::Path { d } => d.clone(),
            Kind::Text(t) => t.laid().outline(),
            Kind::Image(p) => geom::rect(p.w, p.h, 0.0),
            Kind::Figure(f) => f.outline(),
        }
    }

    /// The width and height the outline has before it's stretched.
    pub fn natural_size(&self) -> (f64, f64) {
        match self {
            Kind::Rect { w, h, .. } | Kind::Ellipse { w, h } | Kind::Polygon { w, h, .. } | Kind::Star { w, h, .. } | Kind::Heart { w, h } => {
                (*w, *h)
            }
            Kind::Line { length } => (*length, 0.0),
            Kind::Path { d } => Bounds::of_polys(&geom::flatten(d, geom::TOLERANCE_MM)).map_or((0.0, 0.0), |b| (b.w(), b.h())),
            Kind::Text(t) => t.laid().size,
            Kind::Image(p) => (p.w, p.h),
            Kind::Figure(f) => (f.w, f.h),
        }
    }

    /// Whether the size is part of the outline (so a rounded corner stays round when it's
    /// stretched), rather than a stretch of it.
    fn sized_by_itself(&self) -> bool {
        !matches!(self, Kind::Path { .. } | Kind::Text(_))
    }

    /// A name for a new shape of this kind.
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Rect { w, h, .. } if (w - h).abs() < 1e-9 => "Square",
            Kind::Rect { .. } => "Rectangle",
            Kind::Ellipse { w, h } if (w - h).abs() < 1e-9 => "Circle",
            Kind::Ellipse { .. } => "Ellipse",
            Kind::Polygon { sides: 3, .. } => "Triangle",
            Kind::Polygon { sides: 5, .. } => "Pentagon",
            Kind::Polygon { sides: 6, .. } => "Hexagon",
            Kind::Polygon { sides: 8, .. } => "Octagon",
            Kind::Polygon { .. } => "Polygon",
            Kind::Star { .. } => "Star",
            Kind::Heart { .. } => "Heart",
            Kind::Line { .. } => "Line",
            Kind::Path { .. } => "Shape",
            Kind::Text(_) => "Text",
            Kind::Image(_) => "Picture",
            Kind::Figure(f) => f.form.label(),
        }
    }
}

/// The basic shapes, to add from the tool rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basic {
    Square,
    Circle,
    Triangle,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Heart,
    Line,
}

impl Basic {
    pub const ALL: [Basic; 9] =
        [Basic::Square, Basic::Circle, Basic::Triangle, Basic::Pentagon, Basic::Hexagon, Basic::Octagon, Basic::Star, Basic::Heart, Basic::Line];

    /// A new shape of this kind, 50 mm across.
    pub fn kind(self) -> Kind {
        let s = 50.0;
        match self {
            Basic::Square => Kind::Rect { w: s, h: s, corner: 0.0 },
            Basic::Circle => Kind::Ellipse { w: s, h: s },
            Basic::Triangle => Kind::Polygon { w: s, h: s * 0.866, sides: 3 },
            Basic::Pentagon => Kind::Polygon { w: s, h: s * 0.951, sides: 5 },
            Basic::Hexagon => Kind::Polygon { w: s * 0.866, h: s, sides: 6 },
            Basic::Octagon => Kind::Polygon { w: s, h: s, sides: 8 },
            Basic::Star => Kind::Star { w: s, h: s * 0.951, points: 5, inner: 0.4 },
            Basic::Heart => Kind::Heart { w: s, h: s * 0.9 },
            Basic::Line => Kind::Line { length: s * 2.0 },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Basic::Square => "Square",
            Basic::Circle => "Circle",
            Basic::Triangle => "Triangle",
            Basic::Pentagon => "Pentagon",
            Basic::Hexagon => "Hexagon",
            Basic::Octagon => "Octagon",
            Basic::Star => "Star",
            Basic::Heart => "Heart",
            Basic::Line => "Line",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Basic::Square => "design.add_square",
            Basic::Circle => "design.add_circle",
            Basic::Triangle => "design.add_triangle",
            Basic::Pentagon => "design.add_pentagon",
            Basic::Hexagon => "design.add_hexagon",
            Basic::Octagon => "design.add_octagon",
            Basic::Star => "design.add_star",
            Basic::Heart => "design.add_heart",
            Basic::Line => "design.add_line",
        }
    }

    pub fn from_command(id: &str) -> Option<Basic> {
        Basic::ALL.into_iter().find(|b| b.command() == id)
    }
}

/// One thing on the mat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u64,
    pub name: String,
    #[serde(flatten)]
    pub kind: Kind,
    /// Where the middle of the shape is, in millimetres from the mat's top-left corner.
    pub x: f64,
    pub y: f64,
    /// Turned clockwise, in degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Stretched across and down; negative mirrors it.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub sx: f64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub sy: f64,
    pub colour: [u8; 3],
    #[serde(default)]
    pub op: Op,
    /// Shapes with the same group move and change together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u64>,
    /// Shapes attached together are cut on one mat, where they are on the canvas (see
    /// [`mats`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// The shapes this one was made from by Unite, Subtract, Intersect or Exclude, in its
    /// own frame, to take it apart again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_from: Vec<Shape>,
    /// The separate pieces of the outline that Contour leaves out, counted in the order the
    /// outline draws them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<usize>,
    /// Bent into an arch, a wave or the like, as a whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<warp::Warp>,
    /// Printed in its colour, then cut out where it printed, rather than only cut.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub print: bool,
    /// The shapes flattened into this one, placed on it as on the mat: they're what prints,
    /// and its outline, round them all, is all that cuts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Shape>,
    /// Printed with a pattern over its colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<pattern::Pattern>,
    /// Drawn with a pen, its inside filled with pen lines too (see [`hatch`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatch: Option<hatch::Hatch>,
}

fn one() -> f64 {
    1.0
}

impl Shape {
    pub fn new(kind: Kind, at: Point) -> Self {
        let name = match &kind {
            Kind::Text(t) => text::label(&t.text),
            other => other.name().to_owned(),
        };
        Self {
            id: 0,
            name,
            kind,
            x: at.0,
            y: at.1,
            rotation: 0.0,
            sx: 1.0,
            sy: 1.0,
            colour: COLOURS[0],
            op: Op::Cut,
            group: None,
            attach: None,
            hidden: false,
            locked: false,
            made_from: Vec::new(),
            left_out: Vec::new(),
            warp: None,
            print: false,
            parts: Vec::new(),
            pattern: None,
            hatch: None,
        }
    }

    /// A shape of any outline, placed where the outline already is.
    pub fn from_path(d: &[El], name: &str) -> Self {
        let (d, at) = geom::centred(d);
        Self { name: name.to_owned(), ..Self::new(Kind::Path { d }, at) }
    }

    /// From the shape's own outline to the mat.
    pub fn matrix(&self) -> Affine {
        Affine::scale(self.sx, self.sy).then(&Affine::rotate(self.rotation)).then(&Affine::translate(self.x, self.y))
    }

    /// The outline before it's moved, turned or stretched, warped, every piece of it.
    pub fn full_outline(&self) -> Vec<El> {
        // A picture is drawn as it is, so its outline isn't bent either.
        let warp = if matches!(self.kind, Kind::Image(_)) { None } else { self.warp.as_ref() };
        warp::warped(self.kind.outline(), warp)
    }

    /// The outline that's drawn and cut, before it's moved, turned or stretched: without the
    /// pieces Contour leaves out.
    pub fn outline(&self) -> Vec<El> {
        contour::leave_out(self.full_outline(), &self.left_out)
    }

    /// The outline where it is on the mat.
    pub fn world(&self) -> Vec<El> {
        geom::transform(&self.outline(), &self.matrix())
    }

    pub fn polys(&self) -> Vec<Poly> {
        geom::flatten(&self.world(), geom::TOLERANCE_MM)
    }

    pub fn bounds(&self) -> Option<Bounds> {
        match Bounds::of_polys(&self.polys()) {
            // Text with no letters yet is still somewhere, so it can be selected and typed in.
            None if matches!(self.kind, Kind::Text(_)) => Some(Bounds::new(self.x, self.y, self.x, self.y)),
            b => b,
        }
    }

    /// The width and height before turning.
    pub fn size(&self) -> (f64, f64) {
        let (w, h) = self.natural_size();
        (w * self.sx.abs(), h * self.sy.abs())
    }

    /// Make the shape `w` × `h` before turning, keeping its middle where it is.
    pub fn set_size(&mut self, w: f64, h: f64) {
        let (w, h) = (w.max(MIN_SIZE_MM), h.max(MIN_SIZE_MM));
        // Warped, its outline isn't its kind's any more, so it's stretched like any outline.
        if self.kind.sized_by_itself() && !self.warp.is_some_and(|w| w.bends()) {
            match &mut self.kind {
                Kind::Rect { w: kw, h: kh, corner } => {
                    (*kw, *kh) = (w, h);
                    *corner = corner.min(w.min(h) / 2.0);
                }
                Kind::Ellipse { w: kw, h: kh }
                | Kind::Polygon { w: kw, h: kh, .. }
                | Kind::Star { w: kw, h: kh, .. }
                | Kind::Heart { w: kw, h: kh } => (*kw, *kh) = (w, h),
                Kind::Line { length } => *length = w,
                Kind::Image(p) => (p.w, p.h) = (w, h),
                Kind::Figure(f) => (f.w, f.h) = (w, h),
                Kind::Path { .. } | Kind::Text(_) => {}
            }
            self.sx = self.sx.signum();
            self.sy = self.sy.signum();
        } else {
            let (nw, nh) = self.natural_size();
            if nw > 1e-9 {
                self.sx = self.sx.signum() * w / nw;
            }
            if nh > 1e-9 {
                self.sy = self.sy.signum() * h / nh;
            }
        }
    }

    /// Whether the point (on the mat) is on the shape: inside a closed outline, or within
    /// `slop` of its line.
    pub fn hit(&self, p: Point, slop: f64) -> bool {
        // Anywhere in a piece of text's box, so the gaps between letters count.
        if let Kind::Text(_) = self.kind {
            let (w, h) = self.natural_size();
            let m = self.matrix();
            let Some((x, y)) = m.invert().map(|inv| inv.apply(p)) else { return false };
            let slop = slop / m.scale_factor().max(1e-9);
            return x.abs() <= w / 2.0 + slop && y.abs() <= h / 2.0 + slop;
        }
        if self.bounds().is_none_or(|b| !b.expand(slop).contains(p)) {
            return false;
        }
        let polys = self.polys();
        // Only what's cut out, or filled with pen lines, is shown filled; a fold or a pen line
        // is only its line.
        ((self.op.fills() || self.pen_fill().is_some()) && geom::inside(&polys, p)) || geom::distance_to(&polys, p) <= slop
    }

    /// Whether the outline has an inside to fill: not a line, nor an outline (such as one
    /// imported) that doesn't come back to where it started.
    pub fn is_closed(&self) -> bool {
        match &self.kind {
            Kind::Line { .. } => false,
            Kind::Path { d } => {
                let mut open = false;
                for e in contour::shown(d, &self.left_out) {
                    match e {
                        El::Move(_) if open => return false,
                        El::Move(_) => open = true,
                        El::Close => open = false,
                        _ => {}
                    }
                }
                !open
            }
            // A single-line font's letters are strokes, with no inside.
            Kind::Text(t) => !t.laid().single_line,
            _ => true,
        }
    }
}

/// Lining shapes up, as the Align menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
}

impl Align {
    pub const ALL: [Align; 6] = [Align::Left, Align::Centre, Align::Right, Align::Top, Align::Middle, Align::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Align::Left => "Align left edges",
            Align::Centre => "Centre across",
            Align::Right => "Align right edges",
            Align::Top => "Align top edges",
            Align::Middle => "Centre down",
            Align::Bottom => "Align bottom edges",
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Align::Left => "design.align_left",
            Align::Centre => "design.align_centre",
            Align::Right => "design.align_right",
            Align::Top => "design.align_top",
            Align::Middle => "design.align_middle",
            Align::Bottom => "design.align_bottom",
        }
    }

    pub fn from_command(id: &str) -> Option<Align> {
        Align::ALL.into_iter().find(|a| a.command() == id)
    }
}

/// Moving shapes in front of or behind others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    Front,
    Forward,
    Backward,
    Back,
}

/// How the material sits on the mat: its size, from the mat's top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub w: f64,
    pub h: f64,
}

impl Default for Material {
    fn default() -> Self {
        Self { w: 304.8, h: 304.8 }
    }
}

/// Material sizes to choose from: (name, width, height) in millimetres.
pub const MATERIAL_SIZES: [(&str, f64, f64); 6] = [
    ("12 × 12 in", 304.8, 304.8),
    ("12 × 24 in", 304.8, 609.6),
    ("Letter", 215.9, 279.4),
    ("A4", 210.0, 297.0),
    ("8.5 × 14 in", 215.9, 355.6),
    ("6 × 12 in", 152.4, 304.8),
];

/// Shape ids to ask about: a list for a few, looked up rather than searched for when there are
/// many, as when everything is selected in a design of thousands of shapes.
enum IdSet<'a> {
    Few(&'a [u64]),
    Many(HashSet<u64>),
}

impl<'a> IdSet<'a> {
    fn new(ids: &'a [u64]) -> Self {
        if ids.len() <= 16 { IdSet::Few(ids) } else { IdSet::Many(ids.iter().copied().collect()) }
    }

    fn contains(&self, id: &u64) -> bool {
        match self {
            IdSet::Few(ids) => ids.contains(id),
            IdSet::Many(ids) => ids.contains(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    pub shapes: Vec<Shape>,
    pub mat: Mat,
    pub material: Material,
    /// Measure in inches rather than millimetres.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inches: bool,
    /// Moving and sizing snap to the grid and to other shapes.
    pub snap: bool,
    pub next_id: u64,
    /// How shapes are nested to save material.
    #[serde(skip_serializing_if = "nest::Settings::is_default")]
    pub nest: nest::Settings,
    /// Cutting the design in tiles, when it's bigger than the material.
    #[serde(skip_serializing_if = "tile::Tiling::is_default")]
    pub tiling: tile::Tiling,
    /// The weeding box and lines cut round the design.
    #[serde(skip_serializing_if = "weed::Weeding::is_default")]
    pub weeding: weed::Weeding,
    /// Cut mirrored across the material, for iron-on, which is cut from the back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mirror_cut: bool,
    /// Printed mirrored across the material, for sublimation and transfer paper, which are
    /// pressed on face down. A design that prints is cut mirrored with it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mirror_print: bool,
    /// How far printed shapes print past the line they're cut along, in millimetres (see
    /// [`bleed`]).
    #[serde(skip_serializing_if = "bleed::is_default")]
    pub bleed: f64,
    /// How many pages it prints on, side by side along the canvas (see [`pages`]).
    #[serde(skip_serializing_if = "pages::is_one")]
    pub pages: usize,
    /// Made into a sticker sheet: its printed shapes bordered and kiss-cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stickers: Option<sticker::Stickers>,
    /// The library material it's cut from (see [`crate::materials`]), by id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_material: Option<String>,
    /// How it's split across mats to cut, once that's been changed by hand (see [`mats`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mats: Vec<mats::MatPlan>,
    /// Cut on a mat for each colour, as the material to load, rather than as it's laid out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_colour: bool,
    /// Marks cut on every colour's mat, to line the layers up by (see [`layering`]).
    #[serde(skip_serializing_if = "layering::Marks::is_default")]
    pub layer_marks: layering::Marks,
    /// Lines dragged out of the rulers for shapes to snap to: never cut, printed or exported.
    #[serde(skip_serializing_if = "guides::Guides::is_default")]
    pub guides: guides::Guides,
    /// Drawing repeats round a centre, for mandalas and snowflakes (see [`symmetry`]).
    #[serde(skip_serializing_if = "symmetry::Symmetry::is_default")]
    pub symmetry: symmetry::Symmetry,
}

impl Default for Design {
    fn default() -> Self {
        Self {
            shapes: Vec::new(),
            mat: Mat::Mat12x12,
            material: Material::default(),
            inches: false,
            snap: true,
            next_id: 1,
            nest: nest::Settings::default(),
            tiling: tile::Tiling::default(),
            weeding: weed::Weeding::default(),
            mirror_cut: false,
            mirror_print: false,
            bleed: bleed::DEFAULT_MM,
            pages: 1,
            stickers: None,
            cut_material: None,
            mats: Vec::new(),
            by_colour: false,
            layer_marks: layering::Marks::default(),
            guides: guides::Guides::default(),
            symmetry: symmetry::Symmetry::default(),
        }
    }
}

impl Design {
    /// The mat's cutting area, (width, length) in millimetres.
    pub fn mat_size(&self) -> (f64, f64) {
        match self.mat {
            Mat::Mat12x12 => (304.8, 304.8),
            Mat::Mat12x24 => (304.8, 609.6),
            Mat::None => (self.material.w, self.material.h),
        }
    }

    /// Where a new shape goes: the middle of the material.
    pub fn middle(&self) -> Point {
        (self.material.w / 2.0, self.material.h / 2.0)
    }

    pub fn get(&self, id: u64) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }

    fn new_id(&mut self) -> u64 {
        let used = self.shapes.iter().flat_map(|s| [s.id, s.group.unwrap_or(0)]).max().unwrap_or(0);
        self.next_id = self.next_id.max(used + 1);
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// "Square 2" when there's already a Square.
    fn fresh_name(&self, base: &str) -> String {
        let base = base_name(base);
        // Looked up rather than searched, so hundreds of copies are named quickly.
        let names: std::collections::HashSet<&str> = self.shapes.iter().map(|s| s.name.as_str()).collect();
        let taken = |n: &str| names.contains(n);
        if !taken(base) {
            return base.to_owned();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_owned())
    }

    /// Add a shape on top, with a colour of its own. Returns its id.
    pub fn add(&mut self, mut shape: Shape) -> u64 {
        shape.id = self.new_id();
        shape.name = self.fresh_name(&shape.name);
        if shape.colour == COLOURS[0] {
            shape.colour = COLOURS.get(self.shapes.len() % COLOURS.len()).copied().unwrap_or(COLOURS[0]);
        }
        let id = shape.id;
        self.shapes.push(shape);
        id
    }

    /// The ids with every shape grouped with them, in drawing order.
    pub fn with_groups(&self, ids: &[u64]) -> Vec<u64> {
        // Looked up rather than searched for: with everything selected, there are thousands.
        let wanted = IdSet::new(ids);
        // The group of each id's shape: the first with the id, the one `get` finds.
        let mut group_of: HashMap<u64, Option<u64>> = HashMap::new();
        for s in self.shapes.iter().filter(|s| wanted.contains(&s.id)) {
            group_of.entry(s.id).or_insert(s.group);
        }
        let groups: Vec<u64> = group_of.into_values().flatten().collect();
        let groups = IdSet::new(&groups);
        self.shapes.iter().filter(|s| wanted.contains(&s.id) || s.group.is_some_and(|g| groups.contains(&g))).map(|s| s.id).collect()
    }

    /// The shapes as things that move on their own: each group, and each shape outside one.
    pub fn units(&self, ids: &[u64]) -> Vec<Vec<u64>> {
        let wanted = IdSet::new(ids);
        // Each group's shapes in drawing order, found the first time a group is wanted.
        let mut members: Option<HashMap<u64, Vec<u64>>> = None;
        let mut out: Vec<Vec<u64>> = Vec::new();
        let mut seen_groups = HashSet::new();
        for s in self.shapes.iter().filter(|s| wanted.contains(&s.id)) {
            match s.group {
                Some(g) if !seen_groups.insert(g) => {}
                Some(g) => {
                    let members = members.get_or_insert_with(|| {
                        let mut m: HashMap<u64, Vec<u64>> = HashMap::new();
                        for o in &self.shapes {
                            if let Some(g) = o.group {
                                m.entry(g).or_default().push(o.id);
                            }
                        }
                        m
                    });
                    out.push(members.get(&g).cloned().unwrap_or_default());
                }
                None => out.push(vec![s.id]),
            }
        }
        out
    }

    /// The box around the shapes.
    pub fn bounds(&self, ids: &[u64]) -> Option<Bounds> {
        let wanted = IdSet::new(ids);
        geom::union_all(self.shapes.iter().filter(|s| wanted.contains(&s.id)).filter_map(Shape::bounds))
    }

    /// The topmost shape shown at the point, if it isn't locked.
    pub fn hit(&self, p: Point, slop: f64) -> Option<u64> {
        self.shapes.iter().rev().find(|s| !s.hidden && !s.locked && s.hit(p, slop)).map(|s| s.id)
    }

    /// The shapes shown whose boxes meet `area`.
    pub fn in_area(&self, area: &Bounds) -> Vec<u64> {
        self.shapes.iter().filter(|s| !s.hidden && !s.locked && s.bounds().is_some_and(|b| b.intersects(area))).map(|s| s.id).collect()
    }

    pub fn move_by(&mut self, ids: &[u64], dx: f64, dy: f64) {
        let wanted = IdSet::new(ids);
        for s in self.shapes.iter_mut().filter(|s| wanted.contains(&s.id)) {
            s.x += dx;
            s.y += dy;
        }
    }

    pub fn delete(&mut self, ids: &[u64]) {
        self.shapes.retain(|s| !ids.contains(&s.id));
    }

    /// Copies of the shapes, `offset` down and right, on top. Groups stay groups (new ones).
    /// Returns the copies' ids.
    pub fn duplicate(&mut self, ids: &[u64], offset: f64) -> Vec<u64> {
        let copies: Vec<Shape> = self.shapes.iter().filter(|s| ids.contains(&s.id)).cloned().collect();
        self.paste(copies, offset)
    }

    /// Add shapes copied from somewhere, `offset` down and right. Returns their new ids.
    pub fn paste(&mut self, shapes: Vec<Shape>, offset: f64) -> Vec<u64> {
        let mut groups: Vec<(u64, u64)> = Vec::new();
        let mut attached: Vec<(u64, u64)> = Vec::new();
        let mut out = Vec::new();
        for mut s in shapes {
            s.x += offset;
            s.y += offset;
            if let Some(g) = s.group {
                let new = match groups.iter().find(|(old, _)| *old == g) {
                    Some((_, n)) => *n,
                    None => {
                        let n = self.new_id();
                        groups.push((g, n));
                        n
                    }
                };
                s.group = Some(new);
            }
            // Copies are attached to each other, not to what they were copied from.
            if let Some(a) = s.attach {
                let new = match attached.iter().find(|(old, _)| *old == a) {
                    Some((_, n)) => *n,
                    None => {
                        let n = self.new_id();
                        attached.push((a, n));
                        n
                    }
                };
                s.attach = Some(new);
            }
            s.id = self.new_id();
            s.name = self.fresh_name(&s.name);
            out.push(s.id);
            self.shapes.push(s);
        }
        out
    }

    /// Group the shapes (and any groups they're in) into one. Returns the group's id.
    pub fn group(&mut self, ids: &[u64]) -> Option<u64> {
        let all = self.with_groups(ids);
        if self.units(&all).len() < 2 {
            return None;
        }
        let g = self.new_id();
        // Grouped shapes sit together, where the topmost of them was.
        let top = self.shapes.iter().rposition(|s| all.contains(&s.id))?;
        let (mut members, mut rest): (Vec<Shape>, Vec<Shape>) = (Vec::new(), Vec::new());
        let mut insert_at = 0;
        for (i, s) in std::mem::take(&mut self.shapes).into_iter().enumerate() {
            if all.contains(&s.id) {
                members.push(Shape { group: Some(g), ..s });
            } else {
                if i < top {
                    insert_at += 1;
                }
                rest.push(s);
            }
        }
        rest.splice(insert_at..insert_at, members);
        self.shapes = rest;
        Some(g)
    }

    pub fn ungroup(&mut self, ids: &[u64]) {
        for id in self.with_groups(ids) {
            if let Some(s) = self.get_mut(id) {
                s.group = None;
            }
        }
    }

    /// Line the shapes up with the box around them all, each group as one; a single shape
    /// or group lines up with the material.
    pub fn align(&mut self, ids: &[u64], how: Align) {
        let units = self.units(ids);
        let target = if units.len() < 2 { Some(Bounds::new(0.0, 0.0, self.material.w, self.material.h)) } else { self.bounds(ids) };
        let Some(t) = target else { return };
        for unit in units {
            let Some(b) = self.bounds(&unit) else { continue };
            let (dx, dy) = match how {
                Align::Left => (t.x0 - b.x0, 0.0),
                Align::Centre => (t.center().0 - b.center().0, 0.0),
                Align::Right => (t.x1 - b.x1, 0.0),
                Align::Top => (0.0, t.y0 - b.y0),
                Align::Middle => (0.0, t.center().1 - b.center().1),
                Align::Bottom => (0.0, t.y1 - b.y1),
            };
            self.move_by(&unit, dx, dy);
        }
    }

    /// Space three or more shapes (or groups) evenly, across or down, between the outermost.
    pub fn distribute(&mut self, ids: &[u64], across: bool) {
        let mut units: Vec<(Vec<u64>, Bounds)> = self.units(ids).into_iter().filter_map(|u| self.bounds(&u).map(|b| (u, b))).collect();
        if units.len() < 3 {
            return;
        }
        let key = |b: &Bounds| if across { b.x0 } else { b.y0 };
        let size = |b: &Bounds| if across { b.w() } else { b.h() };
        units.sort_by(|a, b| key(&a.1).total_cmp(&key(&b.1)));
        let (Some(first), Some(last)) = (units.first(), units.last()) else { return };
        let span = if across { last.1.x1 - first.1.x0 } else { last.1.y1 - first.1.y0 };
        let used: f64 = units.iter().map(|(_, b)| size(b)).sum();
        let gap = (span - used) / (units.len() - 1) as f64;
        let mut at = key(&first.1);
        for (unit, b) in &units {
            let d = at - key(b);
            if across {
                self.move_by(unit, d, 0.0);
            } else {
                self.move_by(unit, 0.0, d);
            }
            at += size(b) + gap;
        }
    }

    /// Move the shapes in front of or behind the others, keeping their own order.
    pub fn arrange(&mut self, ids: &[u64], how: Arrange) {
        let ids = self.with_groups(ids);
        if ids.is_empty() {
            return;
        }
        match how {
            Arrange::Front | Arrange::Back => {
                let (moved, rest): (Vec<Shape>, Vec<Shape>) = std::mem::take(&mut self.shapes).into_iter().partition(|s| ids.contains(&s.id));
                self.shapes = if how == Arrange::Front { [rest, moved].concat() } else { [moved, rest].concat() };
            }
            Arrange::Forward | Arrange::Backward => {
                // Swap each unit with the shape (or group) next to it.
                let forward = how == Arrange::Forward;
                let n = self.shapes.len();
                let order: Vec<usize> = if forward { (0..n).rev().collect() } else { (0..n).collect() };
                for i in order {
                    let Some(s) = self.shapes.get(i) else { continue };
                    if !ids.contains(&s.id) {
                        continue;
                    }
                    let j = if forward { i + 1 } else { i.wrapping_sub(1) };
                    if self.shapes.get(j).is_some_and(|o| !ids.contains(&o.id)) {
                        self.shapes.swap(i, j);
                    }
                }
            }
        }
    }

    /// Stretch the shapes by `fx` across and `fy` down, from the fixed point `anchor`.
    /// Turned shapes keep their shape: they're stretched by the same amount both ways.
    pub fn scale_about(&mut self, ids: &[u64], anchor: Point, fx: f64, fy: f64) {
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            s.x = anchor.0 + (s.x - anchor.0) * fx;
            s.y = anchor.1 + (s.y - anchor.1) * fy;
            let (w, h) = s.size();
            let quarter = (s.rotation.rem_euclid(90.0)).min(90.0 - s.rotation.rem_euclid(90.0)) < 1e-6;
            let (fw, fh) = if !quarter {
                let f = (fx * fy).abs().sqrt();
                (f, f)
            } else if (s.rotation.rem_euclid(180.0) - 90.0).abs() < 1e-6 {
                (fy.abs(), fx.abs())
            } else {
                (fx.abs(), fy.abs())
            };
            s.set_size(w * fw, h * fh);
        }
    }

    /// Mirror the shapes across (left for right) or down (top for bottom), in place.
    pub fn flip(&mut self, ids: &[u64], across: bool) {
        let Some(b) = self.bounds(ids) else { return };
        self.flip_about(ids, b.center(), across);
    }

    /// Mirror the shapes across (left for right) or down (top for bottom) about `centre`:
    /// across a line down through it, or a line across through it.
    pub fn flip_about(&mut self, ids: &[u64], (cx, cy): Point, across: bool) {
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            if across {
                s.x = 2.0 * cx - s.x;
                s.sx = -s.sx;
            } else {
                s.y = 2.0 * cy - s.y;
                s.sy = -s.sy;
            }
            s.rotation = (-s.rotation).rem_euclid(360.0);
        }
    }

    /// Change a piece of text, keeping the edge its lines line up on, and its top, where they
    /// were. Its name follows its first line, unless it's been given a name of its own.
    pub fn set_text(&mut self, id: u64, text: Text) {
        let Some(s) = self.get(id) else { return };
        let Kind::Text(old) = &s.kind else { return };
        let (old_label, new_label) = (text::label(&old.text), text::label(&text.text));
        let named_by_text = [old_label.as_str(), "Text"].contains(&base_name(&s.name));
        let name = (old_label != new_label && named_by_text).then(|| self.fresh_name(&new_label));
        let align = text.align;
        let Some(s) = self.get_mut(id) else { return };
        let (ow, oh) = s.natural_size();
        // Along a path, where the path is stays put.
        let on_path = |k: &Kind| match k {
            Kind::Text(t) if t.path.is_some() => Some(t.laid().offset),
            _ => None,
        };
        let before = on_path(&s.kind);
        if let Kind::Text(old) = &s.kind
            && !contour::same_pieces(old, &text)
        {
            s.left_out.clear();
        }
        let along = text.path.is_some();
        s.kind = Kind::Text(text);
        if let Some(n) = name {
            s.name = n;
        }
        let (nw, nh) = s.natural_size();
        if let (Some(b), Some(a)) = (before, on_path(&s.kind)) {
            let (mx, my) = Affine::scale(s.sx, s.sy).then(&Affine::rotate(s.rotation)).apply((b.0 - a.0, b.1 - a.1));
            s.x += mx;
            s.y += my;
        } else if before.is_none() && !along && (ow > 0.0 || oh > 0.0) {
            let dx = match align {
                text::TextAlign::Left => (nw - ow) / 2.0,
                text::TextAlign::Centre => 0.0,
                text::TextAlign::Right => (ow - nw) / 2.0,
            };
            let (mx, my) = Affine::scale(s.sx, s.sy).then(&Affine::rotate(s.rotation)).apply((dx, (nh - oh) / 2.0));
            s.x += mx;
            s.y += my;
        }
    }

    /// Turn text into shapes of its outline, which no longer change with the font.
    pub fn text_to_shapes(&mut self, ids: &[u64]) {
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            if let Kind::Text(t) = &s.kind {
                s.kind = Kind::Path { d: t.laid().outline() };
            }
        }
    }

    /// Turn text into a shape for each letter, grouped, where the text was. Returns the
    /// letters' ids.
    pub fn text_to_letters(&mut self, ids: &[u64]) -> Vec<u64> {
        let texts: Vec<Shape> = self.shapes.iter().filter(|s| ids.contains(&s.id) && matches!(s.kind, Kind::Text(_))).cloned().collect();
        let mut out = Vec::new();
        for s in texts {
            let Kind::Text(t) = &s.kind else { continue };
            let laid = t.laid();
            let letters: Vec<&text::Letter> = laid.letters.iter().filter(|l| !l.outline.is_empty()).collect();
            let group = match s.group {
                Some(g) => Some(g),
                None if letters.len() > 1 => Some(self.new_id()),
                None => None,
            };
            let m = s.matrix();
            let Some(mut at) = self.shapes.iter().position(|o| o.id == s.id) else { continue };
            // The letters' outlines as the text draws them, warped with the rest of the word.
            let full = s.full_outline();
            let pieces = contour::pieces(&full);
            let mut first = 0;
            for l in letters {
                // Each letter leaves out the pieces of it the text did.
                let count = contour::count(&l.outline);
                let left_out = contour::within(&s.left_out, first, count);
                let outline = pieces.get(first..first + count).unwrap_or_default().concat();
                first += count;
                if left_out.len() == count {
                    continue;
                }
                let (d, c) = geom::centred(&outline);
                let (x, y) = m.apply(c);
                let name = self.fresh_name(if l.text.trim().is_empty() { "Letter" } else { l.text.trim() });
                let id = self.new_id();
                at += 1;
                self.shapes
                    .insert(at.min(self.shapes.len()), Shape { id, name, kind: Kind::Path { d }, x, y, group, left_out, warp: None, ..s.clone() });
                out.push(id);
            }
            self.shapes.retain(|o| o.id != s.id);
        }
        out
    }

    /// Add imported shapes, grouped. They stay where the file put them if that's on the
    /// material; otherwise they go in its middle. Returns their ids.
    pub fn import(&mut self, mut shapes: Vec<Shape>, keep_place: bool) -> Vec<u64> {
        // Pictures too big for the material shrink to fit it.
        for s in &mut shapes {
            if let Kind::Image(p) = &mut s.kind {
                p.fit_within(self.material.w, self.material.h);
            }
        }
        let Some(b) = geom::union_all(shapes.iter().filter_map(Shape::bounds)) else { return Vec::new() };
        let on_material = Bounds::new(0.0, 0.0, self.material.w, self.material.h).expand(0.01).contains_bounds(&b);
        if !(keep_place && on_material) {
            let ((mx, my), (cx, cy)) = (self.middle(), b.center());
            for s in &mut shapes {
                s.x += mx - cx;
                s.y += my - cy;
            }
        }
        if shapes.len() > 1 {
            // Any number does: pasting gives the group an id of its own.
            for s in &mut shapes {
                s.group = Some(1);
            }
        }
        self.paste(shapes, 0.0)
    }

    /// Turn the shapes clockwise by `degrees` about `centre`.
    pub fn rotate_about(&mut self, ids: &[u64], centre: Point, degrees: f64) {
        let m = Affine::translate(-centre.0, -centre.1).then(&Affine::rotate(degrees)).then(&Affine::translate(centre.0, centre.1));
        for s in self.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            (s.x, s.y) = m.apply((s.x, s.y));
            s.rotation = (s.rotation + degrees).rem_euclid(360.0);
        }
    }
}

/// A name without the number added to tell it from another: "Square" for "Square 2".
fn base_name(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((b, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => b,
        _ => name,
    }
}

/// A length as the design measures it: "25.4 mm" or "1 in".
pub fn length_text(mm: f64, inches: bool) -> String {
    if inches { format!("{} in", geom::short(mm / MM_PER_INCH)) } else { format!("{} mm", geom::short(mm)) }
}

/// A distance travelled: millimetres, or metres once it's long; inches stay inches.
pub fn distance_text(mm: f64, inches: bool) -> String {
    if !inches && mm >= 1000.0 { format!("{:.2} m", mm / 1000.0) } else { length_text(mm, inches) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(d: &mut Design, x: f64, y: f64, size: f64) -> u64 {
        d.add(Shape::new(Kind::Rect { w: size, h: size, corner: 0.0 }, (x, y)))
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn a_design_saves_and_reads_back() {
        let mut d = Design::default();
        square(&mut d, 50.0, 50.0, 20.0);
        d.add(Shape::from_path(&geom::parse_svg("M10 10 L30 10 L20 30 Z").unwrap(), "Wedge"));
        d.add(Shape::new(Basic::Star.kind(), (100.0, 100.0)));
        d.add(Shape::new(Kind::Text(Text { curve: 45.0, ..Text::new("Hi") }), (150.0, 150.0)));
        d.inches = true;
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains(r#""type":"path","d":"M-10-"#), "{json}");
        assert!(json.contains(r#""type":"text","text":"Hi","font":"Inter","size":20.0,"curve":45.0"#), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.shapes.len(), 4);
        assert_eq!(back.shapes[3].kind, d.shapes[3].kind);
        assert_eq!(back.shapes[1].name, "Wedge");
        assert!(near(back.shapes[1].x, 20.0) && back.inches);
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
    }

    #[test]
    fn shapes_get_names_colours_and_ids_of_their_own() {
        let mut d = Design::default();
        let a = square(&mut d, 0.0, 0.0, 10.0);
        let b = square(&mut d, 0.0, 0.0, 10.0);
        assert_ne!(a, b);
        assert_eq!(d.get(b).unwrap().name, "Square 2");
        assert_ne!(d.get(a).unwrap().colour, d.get(b).unwrap().colour);
        let c = d.duplicate(&[b], 5.0);
        assert_eq!(d.get(c[0]).unwrap().name, "Square 3");
        assert!(near(d.get(c[0]).unwrap().x, 5.0));
    }

    #[test]
    fn sizing_keeps_corners_round_and_stretches_outlines() {
        let mut s = Shape::new(Kind::Rect { w: 20.0, h: 10.0, corner: 3.0 }, (0.0, 0.0));
        s.set_size(40.0, 30.0);
        assert_eq!(s.kind, Kind::Rect { w: 40.0, h: 30.0, corner: 3.0 });
        let mut p = Shape::from_path(&geom::rect(10.0, 10.0, 0.0), "Box");
        p.sx = -1.0; // mirrored
        p.set_size(30.0, 5.0);
        assert!(near(p.sx, -3.0) && near(p.sy, 0.5));
        let (w, h) = p.size();
        assert!(near(w, 30.0) && near(h, 5.0));
        let b = p.bounds().unwrap();
        assert!(near(b.w(), 30.0) && near(b.h(), 5.0));
    }

    #[test]
    fn turned_shapes_are_hit_where_they_are() {
        let mut s = Shape::new(Kind::Rect { w: 40.0, h: 4.0, corner: 0.0 }, (50.0, 50.0));
        assert!(s.hit((65.0, 50.0), 0.0));
        s.rotation = 90.0;
        assert!(!s.hit((65.0, 50.0), 0.0));
        assert!(s.hit((50.0, 65.0), 0.0));
        let line = Shape::new(Kind::Line { length: 20.0 }, (0.0, 0.0));
        assert!(line.hit((5.0, 0.5), 1.0) && !line.hit((5.0, 2.0), 1.0));
    }

    #[test]
    fn groups_move_as_one() {
        let mut d = Design::default();
        let a = square(&mut d, 10.0, 10.0, 10.0);
        let b = square(&mut d, 40.0, 10.0, 10.0);
        let c = square(&mut d, 80.0, 40.0, 10.0);
        let g = d.group(&[a, c]).unwrap();
        assert_eq!(d.with_groups(&[a]), vec![a, c]);
        assert_eq!(d.units(&[a, b, c]).len(), 2);
        // Grouped shapes sit together, where the topmost was.
        assert_eq!(d.shapes.iter().map(|s| s.id).collect::<Vec<_>>(), vec![b, a, c]);
        assert_eq!(d.get(c).unwrap().group, Some(g));
        // Copies of a group are a new group.
        let copies = d.duplicate(&[a, c], 10.0);
        let cg = d.get(copies[0]).unwrap().group;
        assert!(cg.is_some() && cg != Some(g) && cg == d.get(copies[1]).unwrap().group);
        d.ungroup(&[a]);
        assert!(d.get(a).unwrap().group.is_none() && d.get(c).unwrap().group.is_none());
        assert!(d.group(&[a]).is_none(), "one shape is no group");
    }

    #[test]
    fn many_shapes_are_found_as_a_few_are() {
        // Each id searched for in the list, as it was first written.
        let with_groups = |d: &Design, ids: &[u64]| {
            let groups: Vec<u64> = ids.iter().filter_map(|&id| d.get(id)?.group).collect();
            d.shapes.iter().filter(|s| ids.contains(&s.id) || s.group.is_some_and(|g| groups.contains(&g))).map(|s| s.id).collect::<Vec<u64>>()
        };
        let units = |d: &Design, ids: &[u64]| {
            let mut out: Vec<Vec<u64>> = Vec::new();
            let mut seen_groups = Vec::new();
            for s in d.shapes.iter().filter(|s| ids.contains(&s.id)) {
                match s.group {
                    Some(g) if seen_groups.contains(&g) => {}
                    Some(g) => {
                        seen_groups.push(g);
                        out.push(d.shapes.iter().filter(|o| o.group == Some(g)).map(|o| o.id).collect());
                    }
                    None => out.push(vec![s.id]),
                }
            }
            out
        };
        let bounds = |d: &Design, ids: &[u64]| geom::union_all(d.shapes.iter().filter(|s| ids.contains(&s.id)).filter_map(Shape::bounds));
        let mut d = Design::default();
        for i in 0..300 {
            let id = square(&mut d, f64::from(i % 20) * 12.0, f64::from(i / 20) * 12.0, 8.0);
            // A group of three in every ten, and a pair.
            if i % 10 == 9 {
                d.group(&[id - 2, id - 1, id]);
            } else if i % 10 == 5 {
                d.group(&[id - 1, id]);
            }
        }
        assert!(d.shapes.iter().filter(|s| s.group.is_some()).count() > 50);
        // A shape with another's id, as a file edited by hand might have: the first is the one found.
        let mut twin = d.shapes[40].clone();
        twin.group = None;
        d.shapes.push(twin);
        let all: Vec<u64> = d.shapes.iter().map(|s| s.id).collect();
        let picks: Vec<Vec<u64>> = vec![
            vec![],
            vec![all[3]],
            vec![all[9], all[9], 99_999],
            all.iter().copied().step_by(7).collect(),
            all.iter().copied().step_by(2).chain([99_999, all[5]]).collect(),
            all.clone(),
        ];
        for ids in &picks {
            assert_eq!(d.with_groups(ids), with_groups(&d, ids), "{} ids", ids.len());
            assert_eq!(d.units(ids), units(&d, ids), "{} ids", ids.len());
            assert_eq!(d.bounds(ids), bounds(&d, ids), "{} ids", ids.len());
            let (mut moved, mut one_by_one) = (d.clone(), d.clone());
            moved.move_by(ids, 3.0, -2.0);
            for s in one_by_one.shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
                (s.x, s.y) = (s.x + 3.0, s.y - 2.0);
            }
            assert_eq!(moved, one_by_one, "{} ids", ids.len());
        }
    }

    #[test]
    fn shapes_line_up_and_space_out() {
        let mut d = Design::default();
        let a = square(&mut d, 10.0, 10.0, 10.0);
        let b = square(&mut d, 50.0, 30.0, 20.0);
        let c = square(&mut d, 100.0, 20.0, 10.0);
        d.align(&[a, b, c], Align::Top);
        for id in [a, b, c] {
            assert!(near(d.bounds(&[id]).unwrap().y0, 5.0));
        }
        d.distribute(&[a, b, c], true);
        let (ba, bb, bc) = (d.bounds(&[a]).unwrap(), d.bounds(&[b]).unwrap(), d.bounds(&[c]).unwrap());
        assert!(near(bb.x0 - ba.x1, bc.x0 - bb.x1), "even gaps");
        assert!(near(ba.x0, 5.0) && near(bc.x1, 105.0), "the outermost stay put");
        // One shape lines up with the material.
        d.align(&[a], Align::Centre);
        assert!(near(d.get(a).unwrap().x, d.material.w / 2.0));
    }

    #[test]
    fn shapes_go_in_front_and_behind() {
        let mut d = Design::default();
        let [a, b, c] = [0.0, 1.0, 2.0].map(|x| square(&mut d, x, 0.0, 1.0));
        let order = |d: &Design| d.shapes.iter().map(|s| s.id).collect::<Vec<_>>();
        d.arrange(&[a], Arrange::Front);
        assert_eq!(order(&d), vec![b, c, a]);
        d.arrange(&[a], Arrange::Backward);
        assert_eq!(order(&d), vec![b, a, c]);
        d.arrange(&[c], Arrange::Back);
        assert_eq!(order(&d), vec![c, b, a]);
        d.arrange(&[c], Arrange::Forward);
        assert_eq!(order(&d), vec![b, c, a]);
    }

    #[test]
    fn scaling_and_turning_a_selection_moves_its_shapes_too() {
        let mut d = Design::default();
        let a = square(&mut d, 10.0, 10.0, 10.0);
        let b = square(&mut d, 30.0, 10.0, 10.0);
        d.scale_about(&[a, b], (5.0, 5.0), 2.0, 2.0);
        assert!(near(d.get(b).unwrap().x, 55.0) && near(d.get(b).unwrap().size().0, 20.0));
        d.rotate_about(&[a, b], (35.0, 15.0), 90.0);
        let sa = d.get(a).unwrap();
        assert!(near(sa.x, 35.0) && near(sa.y, -5.0) && near(sa.rotation, 90.0), "{sa:?}");
        // A turned shape stretched across one way changes along its own sides.
        d.scale_about(&[a], (sa.x, sa.y), 1.0, 2.0);
        let (w, h) = d.get(a).unwrap().size();
        assert!(near(w, 40.0) && near(h, 20.0), "{w} {h}");
    }

    #[test]
    fn flipping_mirrors_in_place() {
        let mut d = Design::default();
        let a = d.add(Shape::from_path(&geom::parse_svg("M0 0 L10 0 L0 5 Z").unwrap(), "Wedge"));
        let b = square(&mut d, 30.0, 2.5, 5.0);
        d.get_mut(a).unwrap().rotation = 30.0;
        let before = d.bounds(&[a, b]).unwrap();
        let outline = |d: &Design| d.get(a).unwrap().polys()[0].pts.clone();
        let pts = outline(&d);
        d.flip(&[a, b], true);
        let after = d.bounds(&[a, b]).unwrap();
        assert!(near(before.x0, after.x0) && near(before.x1, after.x1) && near(before.y0, after.y0));
        assert!(near(d.get(b).unwrap().x, before.x0 + before.x1 - 30.0));
        // Every point of the wedge is mirrored about the middle of the selection.
        let mirrored = outline(&d);
        let cx = before.center().0;
        for p in &pts {
            assert!(mirrored.iter().any(|q| near(q.0, 2.0 * cx - p.0) && near(q.1, p.1)), "{p:?}");
        }
        d.flip(&[a, b], true);
        assert!(outline(&d).iter().zip(&pts).all(|(p, q)| near(p.0, q.0) && near(p.1, q.1)), "twice is back");
    }

    fn text(d: &mut Design, s: &str) -> u64 {
        d.add(Shape::new(Kind::Text(Text::new(s)), (100.0, 100.0)))
    }

    fn with_text(d: &Design, id: u64, f: impl FnOnce(&mut Text)) -> Text {
        let Some(Kind::Text(t)) = d.get(id).map(|s| &s.kind) else { panic!("not text") };
        let mut t = t.clone();
        f(&mut t);
        t
    }

    #[test]
    fn text_grows_away_from_the_edge_it_lines_up_on() {
        let mut d = Design::default();
        let id = text(&mut d, "Hi");
        let before = d.get(id).unwrap().bounds().unwrap();
        d.set_text(id, with_text(&d, id, |t| t.text = "Hi there".into()));
        let after = d.get(id).unwrap().bounds().unwrap();
        assert!(near(before.x0, after.x0) && near(before.y0, after.y0), "the left and top stay: {before:?} {after:?}");
        assert!(after.x1 > before.x1 + 20.0);
        assert_eq!(d.get(id).unwrap().name, "Hi there", "the name follows the text");
        // Lined up on the right, it grows to the left.
        d.set_text(id, with_text(&d, id, |t| t.align = text::TextAlign::Right));
        let before = d.get(id).unwrap().bounds().unwrap();
        d.set_text(id, with_text(&d, id, |t| t.text = "Hi there, you".into()));
        let after = d.get(id).unwrap().bounds().unwrap();
        assert!(near(before.x1, after.x1) && after.x0 < before.x0 - 20.0, "{before:?} {after:?}");
        // A name of its own stays.
        d.get_mut(id).unwrap().name = "Greeting".into();
        d.set_text(id, with_text(&d, id, |t| t.text = "Bye".into()));
        assert_eq!(d.get(id).unwrap().name, "Greeting");
    }

    #[test]
    fn text_is_hit_between_its_letters_and_kept_when_its_empty() {
        let mut d = Design::default();
        let id = text(&mut d, "I I");
        let s = d.get(id).unwrap().clone();
        // The middle of "I I" is the space between the letters.
        assert!(!geom::inside(&s.polys(), (100.0, 100.0)));
        assert!(s.hit((100.0, 100.0), 0.0));
        assert!(!s.hit((100.0, 140.0), 1.0));
        d.set_text(id, with_text(&d, id, |t| t.text = String::new()));
        let b = d.get(id).unwrap().bounds().unwrap();
        assert!(near(b.w(), 0.0), "an empty text box is still somewhere");
        assert_eq!(d.bounds(&[id]), Some(b));
    }

    #[test]
    fn text_turns_into_shapes_and_letters_where_it_was() {
        let mut d = Design::default();
        let below = square(&mut d, 10.0, 10.0, 5.0);
        let id = text(&mut d, "Hey");
        let above = square(&mut d, 20.0, 20.0, 5.0);
        d.rotate_about(&[id], (100.0, 100.0), 30.0);
        let world = d.get(id).unwrap().polys();
        let mut shape = d.clone();
        shape.text_to_shapes(&[id]);
        assert!(matches!(shape.get(id).unwrap().kind, Kind::Path { .. }));
        let same = |a: &[Poly], b: &[Poly]| a.iter().flat_map(|p| &p.pts).zip(b.iter().flat_map(|p| &p.pts)).all(|(p, q)| geom::dist(*p, *q) < 1e-6);
        assert!(same(&shape.get(id).unwrap().polys(), &world));
        let letters = d.text_to_letters(&[id]);
        assert_eq!(letters.len(), 3);
        assert!(d.get(id).is_none());
        let names: Vec<&str> = d.shapes.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Square", "H", "e", "y", "Square 2"], "in the text's place");
        assert_eq!(d.units(&letters).len(), 1, "grouped");
        assert!(d.shapes.first().is_some_and(|s| s.id == below) && d.shapes.last().is_some_and(|s| s.id == above));
        let pieces: Vec<Poly> = letters.iter().flat_map(|l| d.get(*l).unwrap().polys()).collect();
        assert!(same(&pieces, &world), "each letter stays where it was");
    }

    #[test]
    fn imports_stay_where_they_are_on_the_material_or_go_in_the_middle() {
        let mut d = Design::default();
        let file = br#"<svg xmlns="http://www.w3.org/2000/svg" width="200mm" height="200mm" viewBox="0 0 200 200">
            <rect x="10" y="10" width="20" height="20"/><path d="M50 50 L80 80" stroke="black"/></svg>"#;
        let shapes = import::svg(file, "x").unwrap();
        let ids = d.import(shapes.clone(), true);
        assert_eq!(d.units(&ids).len(), 1, "grouped");
        let b = d.bounds(&ids).unwrap();
        assert!(near(b.x0, 10.0) && near(b.y0, 10.0), "{b:?}");
        assert!(d.get(ids[0]).unwrap().is_closed() && !d.get(ids[1]).unwrap().is_closed(), "the path is open, so it's a line");
        let again = d.import(shapes, false);
        let (mx, my) = d.middle();
        let c = d.bounds(&again).unwrap().center();
        assert!(near(c.0, mx) && near(c.1, my));
        assert_ne!(d.get(again[0]).unwrap().group, d.get(ids[0]).unwrap().group);
    }

    #[test]
    fn lengths_read_in_either_unit() {
        assert_eq!(length_text(25.4, true), "1 in");
        assert_eq!(length_text(12.345, false), "12.35 mm");
        assert_eq!(distance_text(2967.95, false), "2.97 m");
    }
}
