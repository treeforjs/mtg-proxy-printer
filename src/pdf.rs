//! PDF output: card sheets with registration marks, and the calibration sheet.
//!
//! Pages are exactly the paper size and must be printed at 100% ("actual size"): the cutter
//! measures from the printed registration marks, so any scaling moves every cut.

use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect as PdfRect, Ref, Str, TextStr};
use serde::{Deserialize, Serialize};

use crate::calibration;
use crate::cutpaths;
use crate::images::PreparedImage;
use crate::layout::{PageLayout, Rect, RegMarks};

/// Points per millimetre.
const K: f64 = 72.0 / 25.4;
const FONT: Name<'static> = Name(b"F1");
const FONT_BOLD: Name<'static> = Name(b"F2");

/// What goes in one card slot.
#[derive(Clone, Debug, PartialEq)]
pub enum SlotFill {
    /// An index into the image list.
    Image(usize),
    /// The card's image isn't available: print a labelled placeholder.
    Missing(String),
    /// An image with two lines of text over its lower part, for test sheets.
    Labelled(usize, String, String),
}

/// How printed sheets are turned over to print their backs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flip {
    /// Turned like the page of a book: left and right swap.
    #[default]
    SideToSide,
    /// Turned top to bottom: top and bottom swap.
    TopToBottom,
}

/// Which sides of the sheets a PDF holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sides {
    #[default]
    Fronts,
    Backs,
    /// Each sheet's front, then its back, for printing on both sides.
    Both,
}

/// What goes on the backs of the sheets.
#[derive(Clone, Debug, PartialEq)]
pub struct BackPages {
    /// For each sheet given, the image behind each of its cards (an index into the image
    /// list): a card back, or a double-faced card's back face. None leaves the spot blank.
    pub images: Vec<Vec<Option<usize>>>,
    pub flip: Flip,
    /// Moves every back on its page (mm, right and down positive), to correct how the printer
    /// lines the second side up with the first.
    pub nudge: (f64, f64),
}

/// A small "PROXY" label on each card, so a proxy can't pass for the real card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMark {
    #[default]
    Off,
    /// At the bottom of each card's front.
    Front,
    /// At the bottom of whatever prints behind each card: its card back or back face.
    Back,
}

impl ProxyMark {
    pub const ALL: [ProxyMark; 3] = [ProxyMark::Off, ProxyMark::Front, ProxyMark::Back];

    pub fn is_off(&self) -> bool {
        *self == ProxyMark::Off
    }
}

#[derive(Clone, Debug)]
pub struct PdfOptions {
    pub title: String,
    /// Thin outlines on the cut lines, for cutting by hand.
    pub cut_lines: bool,
    pub footer: bool,
    pub sides: Sides,
    pub backs: Option<BackPages>,
    /// Sheet numbering, for a PDF of some of the sheets: the first one's index (0-based), and
    /// how many there are in all (0: as many as given).
    pub first_sheet: usize,
    pub total_sheets: usize,
    pub proxy_mark: ProxyMark,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: "Card proxies".into(),
            cut_lines: false,
            footer: true,
            sides: Sides::Fronts,
            backs: None,
            first_sheet: 0,
            total_sheets: 0,
            proxy_mark: ProxyMark::Off,
        }
    }
}

/// Helvetica advance widths (1/1000 em) for ASCII 32–126.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584,
    584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667,
    611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500,
    722, 500, 500, 500, 334, 260, 334, 584,
];

/// Width of `s` in mm at `size` points (non-ASCII counts as a wide character).
pub fn text_width_mm(s: &str, size: f64) -> f64 {
    let units: u32 = s.chars().map(|c| (c as usize).checked_sub(32).and_then(|i| HELVETICA.get(i)).map_or(667, |w| u32::from(*w))).sum();
    f64::from(units) / 1000.0 * size / K
}

/// Helvetica in WinAnsi covers ASCII; replace anything else.
fn ascii(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| match c {
            ' '..='~' => c as u8,
            '×' => b'x',
            '–' | '—' => b'-',
            '‘' | '’' => b'\'',
            '“' | '”' => b'"',
            _ => b'?',
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Centre,
    Right,
}

/// Drawing in millimetres from the top-left corner of the page.
struct Canvas {
    c: Content,
    page_h: f64,
}

impl Canvas {
    fn new(page_h: f64) -> Self {
        Self { c: Content::new(), page_h }
    }

    fn pt(v: f64) -> f32 {
        (v * K) as f32
    }

    fn rect_path(&mut self, r: Rect) {
        self.c.rect(Self::pt(r.x), Self::pt(self.page_h - r.y2()), Self::pt(r.w), Self::pt(r.h));
    }

    fn fill_rects(&mut self, rects: &[Rect], gray: f32) {
        self.c.set_fill_gray(gray);
        for r in rects {
            self.rect_path(*r);
        }
        self.c.fill_nonzero();
    }

    fn polyline(&mut self, pts: &[(f64, f64)], width_mm: f64, gray: f32) {
        let mut it = pts.iter();
        let Some(&(x0, y0)) = it.next() else { return };
        self.c.set_stroke_gray(gray).set_line_width(Self::pt(width_mm));
        self.c.move_to(Self::pt(x0), Self::pt(self.page_h - y0));
        for &(x, y) in it {
            self.c.line_to(Self::pt(x), Self::pt(self.page_h - y));
        }
        self.c.stroke();
    }

    fn text(&mut self, x: f64, baseline: f64, size: f64, s: &str, align: Align, bold: bool) {
        let w = text_width_mm(s, size);
        let x = match align {
            Align::Left => x,
            Align::Centre => x - w / 2.0,
            Align::Right => x - w,
        };
        self.c.set_fill_gray(0.0);
        self.c.begin_text();
        self.c.set_font(if bold { FONT_BOLD } else { FONT }, size as f32);
        self.c.next_line(Self::pt(x), Self::pt(self.page_h - baseline));
        self.c.show(Str(&ascii(s)));
        self.c.end_text();
    }

    /// Text turned half a turn about the point it starts from, centred on `x`: it reads the
    /// right way up from the other end of the page. Its glyphs hang below `baseline`.
    fn text_upside_down(&mut self, x: f64, baseline: f64, size: f64, s: &str, bold: bool) {
        let start = x + text_width_mm(s, size) / 2.0;
        self.c.set_fill_gray(0.0);
        self.c.begin_text();
        self.c.set_font(if bold { FONT_BOLD } else { FONT }, size as f32);
        self.c.set_text_matrix([-1.0, 0.0, 0.0, -1.0, Self::pt(start), Self::pt(self.page_h - baseline)]);
        self.c.show(Str(&ascii(s)));
        self.c.end_text();
    }

    /// Draw an image filling `dest`, cut off at `clip`; `upside_down` turns it half a turn.
    fn image(&mut self, name: Name, dest: Rect, clip: Rect, upside_down: bool) {
        self.c.save_state();
        self.rect_path(clip);
        self.c.clip_nonzero();
        self.c.end_path();
        let (w, h, x, y) = (Self::pt(dest.w), Self::pt(dest.h), Self::pt(dest.x), Self::pt(self.page_h - dest.y2()));
        self.c.transform(if upside_down { [-w, 0.0, 0.0, -h, x + w, y + h] } else { [w, 0.0, 0.0, h, x, y] });
        self.c.x_object(name);
        self.c.restore_state();
    }
}

/// Builds a PDF page by page.
struct Doc {
    pdf: Pdf,
    next: i32,
    catalog: Ref,
    tree: Ref,
    fonts: (Ref, Ref),
    pages: Vec<Ref>,
}

impl Doc {
    fn new(title: &str) -> Self {
        let mut d = Self { pdf: Pdf::new(), next: 1, catalog: Ref::new(1), tree: Ref::new(1), fonts: (Ref::new(1), Ref::new(1)), pages: Vec::new() };
        d.catalog = d.alloc();
        d.tree = d.alloc();
        d.fonts = (d.alloc(), d.alloc());
        let info = d.alloc();
        d.pdf.document_info(info).title(TextStr(title)).producer(TextStr("MagicCraft"));
        for (id, name) in [(d.fonts.0, &b"Helvetica"[..]), (d.fonts.1, &b"Helvetica-Bold"[..])] {
            d.pdf.type1_font(id).base_font(Name(name)).encoding_predefined(Name(b"WinAnsiEncoding"));
        }
        d
    }

    fn alloc(&mut self) -> Ref {
        let r = Ref::new(self.next);
        self.next += 1;
        r
    }

    fn image(&mut self, img: &PreparedImage) -> Ref {
        let id = self.alloc();
        let mut x = self.pdf.image_xobject(id, &img.jpeg);
        x.filter(Filter::DctDecode);
        x.width(i32::try_from(img.width).unwrap_or(i32::MAX));
        x.height(i32::try_from(img.height).unwrap_or(i32::MAX));
        x.color_space().device_rgb();
        x.bits_per_component(8);
        x.finish();
        id
    }

    fn page(&mut self, w: f64, h: f64, canvas: Canvas, images: &[(String, Ref)]) {
        let (page, content) = (self.alloc(), self.alloc());
        let data = canvas.c.finish();
        self.pdf.stream(content, &data);
        let mut p = self.pdf.page(page);
        p.media_box(PdfRect::new(0.0, 0.0, Canvas::pt(w), Canvas::pt(h)));
        p.parent(self.tree);
        p.contents(content);
        let mut res = p.resources();
        res.fonts().pair(FONT, self.fonts.0).pair(FONT_BOLD, self.fonts.1);
        let mut xo = res.x_objects();
        for (name, r) in images {
            xo.pair(Name(name.as_bytes()), *r);
        }
        xo.finish();
        res.finish();
        p.finish();
        self.pages.push(page);
    }

    fn finish(mut self) -> Vec<u8> {
        self.pdf.catalog(self.catalog).pages(self.tree);
        let count = i32::try_from(self.pages.len()).unwrap_or(i32::MAX);
        self.pdf.pages(self.tree).kids(self.pages.iter().copied()).count(count);
        self.pdf.finish()
    }
}

/// The area printed for a card: full bleed towards the sheet edge, but never more than half the
/// gap towards a neighbour so adjacent cards don't print over each other.
pub fn print_cell(layout: &PageLayout, index: usize) -> Option<Rect> {
    let slot = layout.slots.get(index)?;
    let inner = layout.bleed.min(layout.gap / 2.0);
    let side = |outer: bool| if outer { layout.bleed } else { inner };
    let (l, r) = (side(slot.col == 0), side(slot.col + 1 == layout.cols));
    let (t, b) = (side(slot.row == 0), side(slot.row + 1 == layout.rows));
    Some(Rect::new(slot.trim.x - l, slot.trim.y - t, slot.trim.w + l + r, slot.trim.h + t + b))
}

fn draw_marks(cv: &mut Canvas, layout: &PageLayout) {
    cv.fill_rects(&layout.marks.rects(), 0.0);
}

/// Where a slot's card back goes on the back of the sheet, as (image, clip): the front's place
/// seen through the paper once the sheet is turned over, then nudged.
pub fn back_place(layout: &PageLayout, index: usize, flip: Flip, nudge: (f64, f64)) -> Option<(Rect, Rect)> {
    let slot = layout.slots.get(index)?;
    let cell = print_cell(layout, index)?;
    Some((turn_rect(layout, slot.bleed, flip, nudge), turn_rect(layout, cell, flip, nudge)))
}

/// Where a rectangle on the front of a sheet is on its back, moved by `nudge`.
fn turn_rect(layout: &PageLayout, r: Rect, flip: Flip, nudge: (f64, f64)) -> Rect {
    let r = match flip {
        Flip::SideToSide => Rect::new(layout.width - r.x - r.w, r.y, r.w, r.h),
        Flip::TopToBottom => Rect::new(r.x, layout.height - r.y - r.h, r.w, r.h),
    };
    Rect::new(r.x + nudge.0, r.y + nudge.1, r.w, r.h)
}

/// What a proxy mark says.
pub const PROXY_MARK_TEXT: &str = "PROXY";
/// The proxy mark's height, and how far it sits above the bottom of the card.
pub const PROXY_MARK_H_MM: f64 = 2.6;
pub const PROXY_MARK_INSET_MM: f64 = 1.3;

/// The proxy mark: a small white label at the bottom of `trim`, a card's trim. `upside_down`
/// for a card turned half a turn on the page, whose bottom is at the top.
fn draw_proxy_mark(cv: &mut Canvas, trim: Rect, upside_down: bool) {
    let size = 5.5;
    let w = text_width_mm(PROXY_MARK_TEXT, size) + 2.0;
    let cx = trim.x + trim.w / 2.0;
    let y = if upside_down { trim.y + PROXY_MARK_INSET_MM } else { trim.y2() - PROXY_MARK_INSET_MM - PROXY_MARK_H_MM };
    let label = Rect::new(cx - w / 2.0, y, w, PROXY_MARK_H_MM);
    cv.fill_rects(&[label], 1.0);
    if upside_down {
        cv.text_upside_down(cx, label.y + 0.75, size, PROXY_MARK_TEXT, true);
    } else {
        cv.text(cx, label.y2() - 0.75, size, PROXY_MARK_TEXT, Align::Centre, true);
    }
}

/// A small line of text in the bottom margin, right-aligned, if it clears the cards, whose
/// lowest edge is at `lowest_card`.
fn draw_footer(cv: &mut Canvas, layout: &PageLayout, text: &str, printer_margin: f64, lowest_card: f64) {
    let size = 6.0;
    let baseline = layout.height - printer_margin.max(2.0) - 0.6;
    let top = baseline - size / K;
    if top < lowest_card + 0.5 {
        return;
    }
    let right = layout.width - printer_margin.max(2.0) - 1.0;
    // Shrink rather than run into the bottom-left registration bracket.
    let room = right - (layout.marks.x + layout.marks.length + layout.clearance + 2.0);
    let w = text_width_mm(text, size);
    let size = if w > room && w > 0.0 { size * room / w } else { size };
    if size >= 3.5 {
        cv.text(right, baseline, size, text, Align::Right, false);
    }
}

/// The card sheets. `sheets[i][j]` fills slot `j` of sheet `i`.
pub fn sheets_pdf(layout: &PageLayout, images: &[PreparedImage], sheets: &[Vec<SlotFill>], printer_margin: f64, opts: &PdfOptions) -> Vec<u8> {
    let mut doc = Doc::new(&opts.title);
    let refs: Vec<Ref> = images.iter().map(|img| doc.image(img)).collect();
    let total = if opts.total_sheets == 0 { sheets.len() } else { opts.total_sheets };
    let lowest_card = layout.slots.iter().map(|s| s.bleed.y2()).fold(0.0, f64::max);
    for (n, sheet) in sheets.iter().enumerate() {
        let number = opts.first_sheet + n + 1;
        if opts.sides != Sides::Backs {
            front_page(&mut doc, &refs, layout, sheet, printer_margin, opts, (number, total), lowest_card);
        }
        if let (Some(back), true) = (&opts.backs, opts.sides != Sides::Fronts) {
            let images = back.images.get(n).map_or(&[][..], Vec::as_slice);
            back_page(&mut doc, &refs, layout, images, (back.flip, back.nudge), printer_margin, opts, (number, total));
        }
    }
    doc.finish()
}

/// The back of a sheet: behind each card, its image in `images` (or nothing), turned over the
/// way the paper is, and the sheet's number.
#[allow(clippy::too_many_arguments)]
fn back_page(
    doc: &mut Doc,
    refs: &[Ref],
    layout: &PageLayout,
    images: &[Option<usize>],
    (flip, nudge): (Flip, (f64, f64)),
    printer_margin: f64,
    opts: &PdfOptions,
    (number, total): (usize, usize),
) {
    let mut cv = Canvas::new(layout.height);
    let mut used: Vec<(String, Ref)> = Vec::new();
    let mut lowest: f64 = 0.0;
    for (j, image) in images.iter().enumerate() {
        let Some((i, r)) = image.and_then(|i| refs.get(i).map(|r| (i, *r))) else { continue };
        let Some((dest, clip)) = back_place(layout, j, flip, nudge) else { continue };
        let name = format!("Im{i}");
        cv.image(Name(name.as_bytes()), dest, clip, flip == Flip::TopToBottom);
        if let (ProxyMark::Back, Some(slot)) = (opts.proxy_mark, layout.slots.get(j)) {
            draw_proxy_mark(&mut cv, turn_rect(layout, slot.trim, flip, nudge), flip == Flip::TopToBottom);
        }
        lowest = lowest.max(dest.y2());
        if !used.iter().any(|(n, _)| *n == name) {
            used.push((name, r));
        }
    }
    if opts.footer {
        draw_footer(&mut cv, layout, &format!("{} - back of sheet {number} of {total}", opts.title), printer_margin, lowest);
    }
    doc.page(layout.width, layout.height, cv, &used);
}

/// The front of a sheet: its cards, the registration marks and a footer.
#[allow(clippy::too_many_arguments)]
fn front_page(
    doc: &mut Doc,
    refs: &[Ref],
    layout: &PageLayout,
    sheet: &[SlotFill],
    printer_margin: f64,
    opts: &PdfOptions,
    (number, total): (usize, usize),
    lowest_card: f64,
) {
    {
        let mut cv = Canvas::new(layout.height);
        let mut used: Vec<(String, Ref)> = Vec::new();
        for (j, fill) in sheet.iter().enumerate() {
            let (Some(slot), Some(cell)) = (layout.slots.get(j), print_cell(layout, j)) else { continue };
            match fill {
                SlotFill::Image(i) => {
                    let Some(r) = refs.get(*i) else { continue };
                    let name = format!("Im{i}");
                    if !used.iter().any(|(n, _)| *n == name) {
                        used.push((name.clone(), *r));
                    }
                    cv.image(Name(name.as_bytes()), slot.bleed, cell, false);
                    if opts.proxy_mark == ProxyMark::Front {
                        draw_proxy_mark(&mut cv, slot.trim, false);
                    }
                }
                SlotFill::Labelled(i, line1, line2) => {
                    let Some(r) = refs.get(*i) else { continue };
                    let name = format!("Im{i}");
                    if !used.iter().any(|(n, _)| *n == name) {
                        used.push((name.clone(), *r));
                    }
                    cv.image(Name(name.as_bytes()), slot.bleed, cell, false);
                    let label = Rect::new(slot.trim.x + 3.0, slot.trim.y2() - 15.0, slot.trim.w - 6.0, 10.0);
                    cv.fill_rects(&[label], 1.0);
                    let centre = label.x + label.w / 2.0;
                    cv.text(centre, label.y + 4.2, 8.0, line1, Align::Centre, true);
                    cv.text(centre, label.y + 8.0, 6.5, line2, Align::Centre, false);
                }
                SlotFill::Missing(card) => {
                    cv.fill_rects(&[slot.trim], 0.92);
                    cv.text(slot.trim.x + slot.trim.w / 2.0, slot.trim.y + slot.trim.h / 2.0, 9.0, card, Align::Centre, true);
                    cv.text(slot.trim.x + slot.trim.w / 2.0, slot.trim.y + slot.trim.h / 2.0 + 5.0, 7.0, "Image missing", Align::Centre, false);
                }
            }
            if opts.cut_lines {
                cv.polyline(&cutpaths::rounded_rect(slot.trim, layout.corner_radius, 0.0), 0.1, 0.5);
            }
        }
        draw_marks(&mut cv, layout);
        if opts.footer {
            let text = format!(
                "{} - sheet {number} of {total} - {} {} - print at 100% (actual size)",
                opts.title,
                layout.paper.cups_media,
                layout.orientation_label()
            );
            draw_footer(&mut cv, layout, &text, printer_margin, lowest_card);
        }
        doc.page(layout.width, layout.height, cv, &used);
    }
}

/// The calibration sheet: registration marks plus five ruler targets (see [`calibration`]).
pub fn calibration_pdf(layout: &PageLayout, printer_margin: f64) -> Vec<u8> {
    use calibration::*;
    let mut doc = Doc::new("Cutter calibration");
    let mut cv = Canvas::new(layout.height);
    draw_marks(&mut cv, layout);
    let centres = target_centres(layout);
    let line = 0.15;
    for (n, &(cx, cy)) in centres.iter().enumerate() {
        // A small cross marks the target's reference point, numbered as in the app.
        cv.polyline(&[(cx - 1.0, cy), (cx + 1.0, cy)], line, 0.0);
        cv.polyline(&[(cx, cy - 1.0), (cx, cy + 1.0)], line, 0.0);
        cv.text(cx - 2.0, cy + 1.2, 9.0, &(n + 1).to_string(), Align::Right, true);
        for t in ticks() {
            let major = (t.round() - t).abs() < 1e-9;
            let len = if major { TICK_LEN_MAJOR_MM } else { TICK_LEN_MM };
            // X ruler below the centre: vertical ticks, read against a vertical slit.
            cv.polyline(&[(cx + t, cy + RULER_GAP_MM), (cx + t, cy + RULER_GAP_MM + len)], line, 0.0);
            // Y ruler right of the centre: horizontal ticks, read against a horizontal slit.
            cv.polyline(&[(cx + RULER_GAP_MM, cy + t), (cx + RULER_GAP_MM + len, cy + t)], line, 0.0);
            let even = (t / 2.0).round() * 2.0 == t;
            if even {
                let label = format!("{t:+.0}").replace("+0", "0");
                cv.text(cx + t, cy + SLIT_END_MM + 1.9, 4.0, &label, Align::Centre, false);
                cv.text(cx + SLIT_END_MM + 0.8, cy + t + 0.5, 4.0, &label, Align::Left, false);
            }
        }
        cv.text(cx - RULER_RANGE_MM - 1.0, cy + RULER_GAP_MM + 2.5, 6.0, "X", Align::Right, true);
        cv.text(cx + RULER_GAP_MM + 1.5, cy - RULER_RANGE_MM - 1.2, 6.0, "Y", Align::Centre, true);
    }
    // Instructions between the two top targets.
    if let (Some(&(lx, ty)), Some(&(rx, _))) = (centres.first(), centres.get(1)) {
        let (x0, x1) = (lx + SLIT_END_MM + 8.0, rx - RULER_RANGE_MM - 6.0);
        let lines = [
            ("Cutter calibration", true),
            ("1. Print this page at 100% (actual size), never fit to page.", false),
            ("2. Put it on the mat with this corner at the top left, load the mat and choose Cut calibration sheet.", false),
            ("3. At each numbered target, read the tick where the slit crosses the X ruler and the Y ruler.", false),
            ("    Right and down are positive. Halfway between ticks is fine: 0.25.", false),
            ("4. Enter all ten readings under Calibration and choose Apply readings. The app corrects the", false),
            ("    shift, and any stretch from the sheet feed, then tells you how closely the targets agree.", false),
        ];
        let widest = lines.iter().map(|(s, _)| text_width_mm(s, 7.0)).fold(0.0, f64::max);
        let size = if widest > x1 - x0 && widest > 0.0 { 7.0 * (x1 - x0) / widest } else { 7.0 };
        for (i, (s, bold)) in lines.iter().enumerate() {
            let size = if *bold { size * 1.3 } else { size };
            cv.text(x0, ty + 2.0 + i as f64 * 4.2 * size / 7.0 + if i > 0 { 1.5 } else { 0.0 }, size, s, Align::Left, *bold);
        }
    }
    draw_footer(
        &mut cv,
        layout,
        &format!("Calibration - {} {} - print at 100% (actual size)", layout.paper.cups_media, layout.orientation_label()),
        printer_margin,
        layout.slots.iter().map(|s| s.bleed.y2()).fold(0.0, f64::max),
    );
    doc.page(layout.width, layout.height, cv, &[]);
    doc.finish()
}

/// A block of text in the middle of a page, shrunk to fit `width`: a centred heading, then
/// lines that start level with each other.
fn middle_text(cv: &mut Canvas, layout: &PageLayout, width: f64, heading: &str, lines: &[&str]) {
    let widest = lines.iter().map(|s| text_width_mm(s, 7.0)).fold(0.0, f64::max);
    let size = if widest > width && widest > 0.0 { 7.0 * width / widest } else { 7.0 };
    let gap = 4.2 * size / 7.0;
    let mut y = layout.height / 2.0 - gap * (lines.len() + 1) as f64 / 2.0;
    cv.text(layout.width / 2.0, y, size * 1.3, heading, Align::Centre, true);
    y += gap + 1.5;
    let left = (layout.width - widest * size / 7.0) / 2.0;
    for s in lines {
        cv.text(left, y, size, s, Align::Left, false);
        y += gap;
    }
}

/// The back alignment test (see [`crate::backalign`]): `Sides::Fronts` for its front, `Backs`
/// for its back, `Both` for both pages. The grids go where backs printed with `nudge` would.
pub fn back_test_pdf(layout: &PageLayout, flip: Flip, nudge: (f64, f64), printer_margin: f64, sides: Sides) -> Vec<u8> {
    use crate::backalign::{CROSS_MM, GRID_MM, GRID_STEP_MM, TARGET_NAMES, cross_centres, grid_centres};
    let mut doc = Doc::new("Back alignment test");
    let paper = format!("{} {}", layout.paper.cups_media, layout.orientation_label());
    let grids = grid_centres(layout, flip);
    let text_width = match (grids.first(), grids.get(1)) {
        (Some(l), Some(r)) => r.0 - l.0 - 2.0 * (GRID_MM + 6.0),
        _ => layout.width / 2.0,
    };
    if sides != Sides::Backs {
        let mut cv = Canvas::new(layout.height);
        for (n, &(cx, cy)) in cross_centres(layout, flip).iter().enumerate() {
            cv.polyline(&[(cx - CROSS_MM, cy), (cx + CROSS_MM, cy)], 0.2, 0.0);
            cv.polyline(&[(cx, cy - CROSS_MM), (cx, cy + CROSS_MM)], 0.2, 0.0);
            cv.text(cx + 1.0, cy - 1.0, 8.0, &(n + 1).to_string(), Align::Left, true);
        }
        let turn = match flip {
            Flip::SideToSide => "side to side, like a book's page",
            Flip::TopToBottom => "top to bottom, like a notepad's page",
        };
        let lines = [
            "1. Print this side at 100% (actual size), on the paper you print cards on.".to_owned(),
            format!("2. Turn the sheet over {turn}, put it back in the tray as you would to print card backs,"),
            "    and print the test's back.".to_owned(),
        ];
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        middle_text(&mut cv, layout, text_width, "Back alignment test: front", &lines);
        let lowest = cross_centres(layout, flip).iter().map(|c| c.1 + CROSS_MM).fold(0.0, f64::max);
        draw_footer(&mut cv, layout, &format!("Back alignment test - front - {paper} - print at 100% (actual size)"), printer_margin, lowest);
        doc.page(layout.width, layout.height, cv, &[]);
    }
    if sides != Sides::Fronts {
        let mut cv = Canvas::new(layout.height);
        let steps = (GRID_MM / GRID_STEP_MM).round() as i32;
        for (n, &(gx, gy)) in grids.iter().enumerate() {
            let (cx, cy) = (gx + nudge.0, gy + nudge.1);
            // The zero lines last, over the others.
            for i in (-steps..=steps).filter(|i| *i != 0).chain([0]) {
                let v = f64::from(i) * GRID_STEP_MM;
                let (width, gray) = match i {
                    0 => (0.2, 0.0),
                    _ if i % 2 == 0 => (0.1, 0.35),
                    _ => (0.06, 0.6),
                };
                cv.polyline(&[(cx + v, cy - GRID_MM), (cx + v, cy + GRID_MM)], width, gray);
                cv.polyline(&[(cx - GRID_MM, cy + v), (cx + GRID_MM, cy + v)], width, gray);
                if i % 4 == 0 && i.abs() < steps {
                    let label = format!("{v:.0}");
                    cv.text(cx + v, cy + GRID_MM + 2.2, 4.5, &label, Align::Centre, false);
                    cv.text(cx + GRID_MM + 0.8, cy + v + 0.6, 4.5, &label, Align::Left, false);
                }
            }
            let name = TARGET_NAMES.get(n).copied().unwrap_or_default();
            cv.text(cx - GRID_MM, cy - GRID_MM - 1.2, 7.0, &format!("{} {name}", n + 1), Align::Left, true);
        }
        let lines = [
            "3. Hold the sheet up to a bright light, or push a pin through the middle of each cross on the front.",
            "    Read where each cross lands on the grid behind it: right and down are positive,",
            "    and the small squares are 0.5 mm. A cross that misses its grid means the sheet",
            "    went in turned the other way.",
            "4. Enter the readings under Back alignment and choose Apply readings.",
        ];
        middle_text(&mut cv, layout, text_width, "Back alignment test: back", &lines);
        let lowest = grids.iter().map(|g| g.1 + nudge.1 + GRID_MM + 3.0).fold(0.0, f64::max);
        draw_footer(&mut cv, layout, &format!("Back alignment test - back - {paper}"), printer_margin, lowest);
        doc.page(layout.width, layout.height, cv, &[]);
    }
    doc.finish()
}

/// A picture as raw RGB pixels, squeezed with zlib: nothing is lost, so the edges of printed
/// shapes stay sharp where the blade follows them.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatImage {
    pub zlib: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl FlatImage {
    /// From `rgb`: three bytes a pixel, row by row from the top.
    pub fn rgb(rgb: &[u8], width: u32, height: u32) -> Self {
        Self { zlib: miniz_oxide::deflate::compress_to_vec_zlib(rgb, 6), width, height }
    }
}

/// One page of a design to print: its picture over a place on the page (millimetres from
/// its top-left corner), when something prints on it, and the line in its bottom margin
/// saying how to print it.
pub type DesignPage<'a> = (Option<(&'a FlatImage, Rect)>, String);

/// A design's pages, to print and then cut, in one document: on each its picture, the
/// registration marks round it as on card sheets, and its footer.
pub fn design_pdf(title: &str, (width, height): (f64, f64), marks: &RegMarks, pages: &[DesignPage<'_>], printer_margin: f64) -> Vec<u8> {
    let mut doc = Doc::new(title);
    for (picture, footer) in pages {
        let mut cv = Canvas::new(height);
        let mut used: Vec<(String, Ref)> = Vec::new();
        if let Some((img, place)) = picture {
            let id = doc.alloc();
            let mut x = doc.pdf.image_xobject(id, &img.zlib);
            x.filter(Filter::FlateDecode);
            x.width(i32::try_from(img.width).unwrap_or(i32::MAX));
            x.height(i32::try_from(img.height).unwrap_or(i32::MAX));
            x.color_space().device_rgb();
            x.bits_per_component(8);
            x.finish();
            cv.image(Name(b"Im0"), *place, *place, false);
            used.push(("Im0".to_owned(), id));
        }
        cv.fill_rects(&marks.rects(), 0.0);
        // Below the marks, shrunk rather than run into the bottom-left bracket.
        let size = 6.0;
        let baseline = height - printer_margin.max(2.0) - 0.6;
        let right = width - printer_margin.max(2.0) - 1.0;
        if baseline - size / K > marks.bottom() + 0.5 {
            let room = right - (marks.x + marks.length + 4.0);
            let w = text_width_mm(footer, size);
            let size = if w > room && w > 0.0 { size * room / w } else { size };
            if size >= 3.5 {
                cv.text(right, baseline, size, footer, Align::Right, false);
            }
        }
        doc.page(width, height, cv, &used);
    }
    doc.finish()
}

/// A picture with see-through parts: its colours, and how solid each pixel is (one byte a
/// pixel), each squeezed with zlib.
#[derive(Clone, Debug, PartialEq)]
pub struct ClearImage {
    pub rgb: FlatImage,
    pub alpha: FlatImage,
}

/// One page `width` × `height` mm of drawing: `content`, drawn in points from the page's
/// bottom-left corner, showing the pictures by the names Im0, Im1 and so on.
pub fn drawing_pdf(title: &str, (width, height): (f64, f64), content: Content, pictures: &[ClearImage]) -> Vec<u8> {
    let mut doc = Doc::new(title);
    let mut used: Vec<(String, Ref)> = Vec::new();
    for (i, p) in pictures.iter().enumerate() {
        let mask = doc.alloc();
        let mut x = doc.pdf.image_xobject(mask, &p.alpha.zlib);
        x.filter(Filter::FlateDecode);
        x.width(i32::try_from(p.alpha.width).unwrap_or(i32::MAX));
        x.height(i32::try_from(p.alpha.height).unwrap_or(i32::MAX));
        x.color_space().device_gray();
        x.bits_per_component(8);
        x.finish();
        let id = doc.alloc();
        let mut x = doc.pdf.image_xobject(id, &p.rgb.zlib);
        x.filter(Filter::FlateDecode);
        x.width(i32::try_from(p.rgb.width).unwrap_or(i32::MAX));
        x.height(i32::try_from(p.rgb.height).unwrap_or(i32::MAX));
        x.color_space().device_rgb();
        x.bits_per_component(8);
        x.s_mask(mask);
        x.finish();
        used.push((format!("Im{i}"), id));
    }
    doc.page(width, height, Canvas { c: content, page_h: height }, &used);
    doc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutSettings, compute_layout};

    fn tiny_jpeg() -> PreparedImage {
        let img = image::RgbImage::from_pixel(65, 90, image::Rgb([200, 30, 30]));
        PreparedImage { jpeg: crate::images::encode_jpeg(&img).unwrap(), width: 65, height: 90 }
    }

    #[test]
    fn cells_trim_bleed_towards_neighbours() {
        let s = LayoutSettings { bleed_mm: 3.0, gap_mm: 2.0, ..Default::default() };
        let l = compute_layout(&s).unwrap();
        let c = print_cell(&l, 0).unwrap();
        let t = l.slots[0].trim;
        assert!((t.x - c.x - 3.0).abs() < 1e-9, "outer edge keeps full bleed");
        assert!((c.x2() - t.x2() - 1.0).abs() < 1e-9, "inner edge stops at half the gap");
    }

    #[test]
    fn sheets_pdf_has_one_page_per_sheet_and_shares_images() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let sheets = vec![vec![SlotFill::Image(0); 8], vec![SlotFill::Image(0), SlotFill::Missing("Sol Ring".into())]];
        let pdf = sheets_pdf(&l, &[tiny_jpeg()], &sheets, 3.0, &PdfOptions { cut_lines: true, ..Default::default() });
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-"));
        assert!(text.contains("/Count 2"));
        assert_eq!(text.matches("/Subtype /Image").count(), 1);
        assert!(text.contains("/MediaBox [0 0 792 612]"), "letter landscape");
    }

    #[test]
    fn backs_land_behind_their_fronts() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let front = l.slots[0].bleed;
        let (b, _) = back_place(&l, 0, Flip::SideToSide, (0.0, 0.0)).unwrap();
        assert!((b.x - (l.width - front.x - front.w)).abs() < 1e-9 && (b.y - front.y).abs() < 1e-9, "mirrored across");
        let (b, _) = back_place(&l, 0, Flip::TopToBottom, (0.0, 0.0)).unwrap();
        assert!((b.y - (l.height - front.y - front.h)).abs() < 1e-9 && (b.x - front.x).abs() < 1e-9, "mirrored down");
        let (n, _) = back_place(&l, 0, Flip::TopToBottom, (1.0, -0.5)).unwrap();
        assert!((n.x - b.x - 1.0).abs() < 1e-9 && (n.y - b.y + 0.5).abs() < 1e-9, "nudged after turning");
        assert!(back_place(&l, l.slots.len(), Flip::SideToSide, (0.0, 0.0)).is_none());
    }

    #[test]
    fn labelled_slots_carry_their_text() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let sheets = vec![vec![SlotFill::Labelled(0, "1. Brightness -10".into(), "Contrast +0, saturation +0".into())]];
        let pdf = sheets_pdf(&l, &[tiny_jpeg()], &sheets, 3.0, &PdfOptions::default());
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("1. Brightness -10") && text.contains("saturation +0"));
    }

    #[test]
    fn calibration_pdf_is_one_page() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let pdf = calibration_pdf(&l, 3.0);
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 1"));
    }

    #[test]
    fn proxy_marks_go_on_the_side_chosen() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let sheets = vec![vec![SlotFill::Image(0); 2]];
        let backs = BackPages { images: vec![vec![Some(0), Some(0)]], flip: Flip::TopToBottom, nudge: (0.0, 0.0) };
        // How many marks, and how many are turned to read from the other end of the page.
        let marks = |proxy_mark| {
            let opts = PdfOptions { sides: Sides::Both, backs: Some(backs.clone()), proxy_mark, ..Default::default() };
            let text = String::from_utf8_lossy(&sheets_pdf(&l, &[tiny_jpeg()], &sheets, 3.0, &opts)).into_owned();
            (text.matches("(PROXY)").count(), text.matches(" Tm").count())
        };
        assert_eq!(marks(ProxyMark::Off), (0, 0));
        assert_eq!(marks(ProxyMark::Front), (2, 0));
        // Backs turned top to bottom are upside down on the page, and so are their marks.
        assert_eq!(marks(ProxyMark::Back), (2, 2));
    }

    #[test]
    fn back_test_prints_either_side_or_both() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let pages = |sides| {
            let pdf = back_test_pdf(&l, Flip::SideToSide, (0.5, -0.25), 3.0, sides);
            let text = String::from_utf8_lossy(&pdf).into_owned();
            (text.contains("/Count 1"), text.contains("/Count 2"), text.contains("test: front"), text.contains("test: back"))
        };
        assert_eq!(pages(Sides::Fronts), (true, false, true, false));
        assert_eq!(pages(Sides::Backs), (true, false, false, true));
        assert_eq!(pages(Sides::Both), (false, true, true, true));
    }

    #[test]
    fn text_is_measured_and_made_ascii() {
        assert!((text_width_mm("Hello", 10.0) - 2.278 * 25.4 / 72.0 * 10.0).abs() < 1e-9);
        assert_eq!(ascii("12 × 12 – “mat”"), b"12 x 12 - \"mat\"");
    }
}
