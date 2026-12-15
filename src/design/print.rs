//! Print then cut: a design's printed shapes go on a sheet of printer paper the size of the
//! material, with the cutter's registration marks round them, as card sheets have. The sheet
//! goes on the mat, the cutter finds the marks, and cuts each outline where it printed.
//!
//! The page is the material, so a point on the page is the same point on the mat: the design
//! needs no moving to print. The marks follow the project's registration mark settings.

use tiny_skia::{BlendMode, Paint, Pixmap, Transform};

use super::geom::{self, Bounds, Point, Poly};
use super::render::{self, Placement};
use super::{Design, Kind, MM_PER_INCH, Shape, bleed, cut, mirror, pages, sticker};
use crate::cutpaths;
use crate::cutter::Stage;
use crate::cutter::gpgl::CutSettings;
use crate::layout::{CUTTER_MAX_WIDTH_MM, LayoutSettings, PAPER_SIZES, PaperSize, REG_LENGTH_MAX_MM, REG_SQUARE_MM, Rect, RegMarks};
use crate::pdf;

/// How finely printed shapes are drawn for the printer: plenty for an inkjet, with edges
/// sharp where the blade follows them.
pub const DPI: f64 = 300.0;

/// The sheet a design prints on.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub paper: PaperSize,
    pub landscape: bool,
    pub width: f64,
    pub height: f64,
    pub marks: RegMarks,
    /// White space kept round each mark, so the cutter's sensor can find it.
    pub clearance: f64,
    pub printer_margin: f64,
}

impl Page {
    /// The area the marks span: everything printed and cut has to be inside it.
    pub fn area(&self) -> Bounds {
        bounds_of(&self.marks.area())
    }

    /// Where nothing may print: each mark and the white space round it.
    pub fn clear_zones(&self) -> Vec<Bounds> {
        self.marks.keepout_zones(self.clearance).iter().map(bounds_of).collect()
    }

    /// "Letter portrait".
    pub fn label(&self) -> String {
        format!("{} {}", self.paper.cups_media, if self.landscape { "landscape" } else { "portrait" })
    }
}

fn bounds_of(r: &Rect) -> Bounds {
    Bounds::new(r.x, r.y, r.x2(), r.y2())
}

/// The shapes that print: shown, with an inside to fill, and set to print; and pictures,
/// which are never cut.
pub fn printed(design: &Design) -> impl Iterator<Item = &Shape> {
    design.shapes.iter().filter(|s| !s.hidden && ((s.print && s.is_closed()) || matches!(s.kind, Kind::Image(_))))
}

/// Whether anything in the design prints, so it's printed before it's cut.
pub fn prints(design: &Design) -> bool {
    printed(design).next().is_some()
}

/// The sheet of paper the material is, with the registration marks round its edge.
pub fn page(design: &Design, layout: &LayoutSettings) -> Result<Page, String> {
    // The printed page goes on a mat to be cut: the printer doesn't print on the roll.
    if design.mat == crate::cutter::gpgl::Mat::None {
        return Err("A design that prints is cut from the printed page on a mat, not from the roll. Choose a mat under Mat.".into());
    }
    let (w, h) = (design.material.w, design.material.h);
    let near = |a: f64, b: f64| (a - b).abs() < 0.6;
    let found = PAPER_SIZES.iter().find_map(|p| {
        if near(p.width, w) && near(p.height, h) {
            Some((*p, false))
        } else if near(p.height, w) && near(p.width, h) {
            Some((*p, true))
        } else {
            None
        }
    });
    let Some((paper, landscape)) = found else {
        return Err("To print, the material has to be a sheet the printer takes: Letter, A4 or Legal. Choose one under Mat.".into());
    };
    if w > CUTTER_MAX_WIDTH_MM + 1e-6 {
        return Err(format!("{} is too wide for the cutter this way round. Turn it the other way under Mat.", paper.cups_media));
    }
    let inset = layout.reg_inset_mm.max(0.0);
    let length = if layout.reg_length_mm > 0.0 { layout.reg_length_mm } else { REG_LENGTH_MAX_MM };
    let marks = RegMarks { x: inset, y: inset, width: w - 2.0 * inset, height: h - 2.0 * inset, thickness: layout.reg_thickness_mm.max(0.1), length };
    if marks.width < 2.0 * length.max(REG_SQUARE_MM) || marks.height < 2.0 * length.max(REG_SQUARE_MM) {
        return Err("The registration marks are too far in to leave room for the design. Bring them out under Registration marks.".into());
    }
    Ok(Page { paper, landscape, width: w, height: h, marks, clearance: layout.reg_clearance_mm.max(0.0), printer_margin: layout.printer_margin_mm })
}

/// Whether the segment from `a` to `b` meets the box.
fn segment_meets(a: Point, b: Point, z: &Bounds) -> bool {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    for (p, q) in [(-dx, a.0 - z.x0), (dx, z.x1 - a.0), (-dy, a.1 - z.y0), (dy, z.y1 - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Whether a filled outline reaches into the box: an edge through it, or the box inside it.
fn meets(polys: &[Poly], z: &Bounds) -> bool {
    polys.iter().any(|p| p.cut_points().windows(2).any(|w| matches!(w, [a, b] if segment_meets(*a, *b, z)))) || geom::inside(polys, z.center())
}

/// What stops the design printing and then being cut where it printed: the page, a printed
/// shape outside the marks or over the space they need, or a cut the cutter can't reach once
/// it has found them; on every page, when it has several. The page when there's nothing.
pub fn check(design: &Design, layout: &LayoutSettings) -> Result<Page, String> {
    if pages::count(design) <= 1 {
        return check_page(design, layout);
    }
    let page = page(design, layout)?;
    for k in pages::filled(design) {
        let Some(on) = pages::on_page(design, k) else { continue };
        let n = k + 1;
        if !prints(&on) {
            return Err(format!(
                "Nothing prints on page {n}, so there'd be no marks to cut it by. Move its shapes onto a page that prints, or make one print."
            ));
        }
        check_page(&on, layout).map_err(|e| format!("Page {n}: {e}"))?;
    }
    Ok(page)
}

/// [`check`] for a page of its own.
fn check_page(design: &Design, layout: &LayoutSettings) -> Result<Page, String> {
    let page = page(design, layout)?;
    // Where the ink lands (stickers' borders and all), mirrored or not; the cut follows it.
    let shown = sticker::cut_design(design);
    let shown = mirror::as_printed(&shown);
    let design = shown.as_ref();
    let area = page.area().expand(1e-6);
    let zones = page.clear_zones();
    for s in printed(design) {
        let polys = s.polys();
        let Some(b) = Bounds::of_polys(&polys) else { continue };
        if !area.contains_bounds(&b) {
            return Err(format!("{} prints outside the registration marks, where it can't be cut out. Move it inside the dashed line.", s.name));
        }
        if zones.iter().any(|z| b.intersects(z) && meets(&polys, z)) {
            return Err(format!("{} prints over a registration mark or the space it needs. Move it away from the corner.", s.name));
        }
    }
    for p in cut::pieces(design) {
        if p.poly.pts.iter().any(|&q| !area.contains(q)) {
            let name = design.get(p.shape).map_or("A shape", |s| s.name.as_str());
            return Err(format!(
                "{name} is outside the registration marks, where the cutter can't reach once it has found them. Move it inside the dashed line."
            ));
        }
    }
    Ok(page)
}

/// What stands in the way of cutting the design: anything that stops a design being cut,
/// and for one that prints, anything outside the marks.
pub fn check_cut(design: &Design, layout: &LayoutSettings) -> Result<(), String> {
    if pages::count(design) > 1 {
        check(design, layout)?;
        for on in pages::filled(design).into_iter().filter_map(|k| pages::on_page(design, k)) {
            cut::check(&mirror::as_cut(&on))?;
        }
        return Ok(());
    }
    cut::check(&mirror::as_cut(design))?;
    if prints(design) {
        check(design, layout)?;
    }
    Ok(())
}

/// What prints of the design, `width` × `height` pixels placed by `at`, on a clear
/// background: its printed shapes in drawing order, over their bleed. Nothing prints outside
/// the marks or in the space kept clear round them.
pub fn render(design: &Design, page: &Page, width: u32, height: u32, at: &Placement) -> Option<Pixmap> {
    let m = at.matrix();
    // Mirrored, the whole picture turns over, patterns and pictures in it too.
    let through = if mirror::print_mirrored(design) { mirror::matrix(design).then(&m) } else { m };
    let mut pixmap = match bleed::layer(design, &through, width.max(1), height.max(1), bleed::of(design) * at.scale) {
        Some(under) => under,
        None => Pixmap::new(width.max(1), height.max(1))?,
    };
    // A sticker sheet's borders go under the stickers.
    if let Some(st) = sticker::active(design).filter(|st| st.border > 0.0) {
        let mut paint = Paint::default();
        paint.set_color_rgba8(st.border_colour[0], st.border_colour[1], st.border_colour[2], 255);
        paint.anti_alias = true;
        for s in printed(design) {
            if let Some(path) = render::skia_path(&geom::from_polys(&sticker::border(s, st.border)), &through) {
                pixmap.fill_path(&path, &paint, tiny_skia::FillRule::EvenOdd, Transform::identity(), None);
            }
        }
    }
    for s in printed(design) {
        render::draw_through(&mut pixmap, s, &through, 1.0);
    }
    let (w, h) = (pixmap.width() as f32, pixmap.height() as f32);
    let (ax0, ay0) = m.apply((page.area().x0, page.area().y0));
    let (ax1, ay1) = m.apply((page.area().x1, page.area().y1));
    let (ax0, ay0, ax1, ay1) = (ax0 as f32, ay0 as f32, ax1 as f32, ay1 as f32);
    let mut clear: Vec<(f32, f32, f32, f32)> = vec![(0.0, 0.0, w, ay0), (0.0, ay1, w, h), (0.0, ay0, ax0, ay1), (ax1, ay0, w, ay1)];
    for z in page.clear_zones() {
        let ((x0, y0), (x1, y1)) = (m.apply((z.x0, z.y0)), m.apply((z.x1, z.y1)));
        clear.push((x0 as f32, y0 as f32, x1 as f32, y1 as f32));
    }
    let paint = Paint { blend_mode: BlendMode::Clear, ..Paint::default() };
    for (l, t, r, b) in clear {
        if let Some(rect) = tiny_skia::Rect::from_ltrb(l.max(0.0), t.max(0.0), r.min(w), b.min(h)) {
            pixmap.fill_rect(rect, &paint, Transform::identity(), None);
        }
    }
    Some(pixmap)
}

/// What prints of every page, each drawn as [`render`] draws one, where it is along the
/// canvas.
pub fn render_pages(design: &Design, page: &Page, width: u32, height: u32, at: &Placement) -> Option<Pixmap> {
    if pages::count(design) <= 1 {
        return render(design, page, width, height, at);
    }
    let mut all = Pixmap::new(width.max(1), height.max(1))?;
    for k in pages::filled(design) {
        let Some(on) = pages::on_page(design, k) else { continue };
        let here = Placement { origin: (at.origin.0 + pages::offset(design, k) * at.scale, at.origin.1), ..*at };
        if let Some(px) = render(&on, page, width, height, &here) {
            all.draw_pixmap(0, 0, px.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    Some(all)
}

/// The printed shapes as a picture for the page, at `dpi`, and the box it covers on the page
/// (in millimetres, its corner on a whole pixel), bleed and all. None when nothing prints
/// inside the marks.
pub fn image(design: &Design, page: &Page, dpi: f64) -> Option<(Pixmap, Bounds)> {
    let grow = sticker::active(design).map_or(0.0, |st| st.border.max(0.0)) + bleed::of(design);
    let b = geom::union_all(printed(&mirror::as_printed(design)).filter_map(Shape::bounds))?.expand(grow);
    let a = page.area();
    let b = Bounds::new(b.x0.max(a.x0), b.y0.max(a.y0), b.x1.min(a.x1), b.y1.min(a.y1));
    if b.x0 >= a.x1 || b.y0 >= a.y1 || b.w() <= 0.0 || b.h() <= 0.0 {
        return None;
    }
    let scale = dpi / MM_PER_INCH;
    let (x0, y0) = ((b.x0 * scale).floor() / scale, (b.y0 * scale).floor() / scale);
    let (w, h) = (((b.x1 - x0) * scale).ceil().max(1.0), ((b.y1 - y0) * scale).ceil().max(1.0));
    let at = Placement { scale, origin: (-x0 * scale, -y0 * scale) };
    let pixmap = render(design, page, w as u32, h as u32, &at)?;
    Some((pixmap, Bounds::new(x0, y0, x0 + w / scale, y0 + h / scale)))
}

/// The pixels as RGB on white paper, where nothing prints.
fn on_white(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let paper = 255 - p.alpha();
            [p.red().saturating_add(paper), p.green().saturating_add(paper), p.blue().saturating_add(paper)]
        })
        .collect()
}

/// The design's page as a PDF: what prints, at [`DPI`], with the registration marks round it.
/// Every page with something on it, each with its own marks, when it has several. Print it
/// at 100%.
pub fn pdf(design: &Design, layout: &LayoutSettings, title: &str) -> Result<Vec<u8>, String> {
    pdf_of(design, layout, title, None)
}

/// [`pdf`], of only page `only` (from 0) when it's given.
pub fn pdf_of(design: &Design, layout: &LayoutSettings, title: &str, only: Option<usize>) -> Result<Vec<u8>, String> {
    if !prints(design) {
        return Err("Nothing in this design prints. Select the shapes to print and turn on Print in the inspector.".into());
    }
    let page = check(design, layout)?;
    let n = pages::count(design);
    let mut sheets = Vec::new();
    for k in if n > 1 { pages::filled(design) } else { vec![0] } {
        if only.is_some_and(|o| o != k) {
            continue;
        }
        let Some(on) = pages::on_page(design, k) else { continue };
        let picture =
            image(&on, &page, DPI).map(|(px, b)| (pdf::FlatImage::rgb(&on_white(&px), px.width(), px.height()), Rect::new(b.x0, b.y0, b.w(), b.h())));
        let which = if n > 1 { format!(" - page {} of {n}", k + 1) } else { String::new() };
        sheets.push((picture, format!("{title}{which} - {} - print at 100% (actual size), then cut it out", page.label())));
    }
    if sheets.is_empty() {
        return Err(match only {
            Some(k) if k < n => format!("There's nothing on page {}.", k + 1),
            _ => format!("There's no page {}: the design prints on {}.", only.map_or(0, |k| k + 1), page_count(n)),
        });
    }
    let pages: Vec<pdf::DesignPage<'_>> = sheets.iter().map(|(p, f)| (p.as_ref().map(|(i, r)| (i, *r)), f.clone())).collect();
    Ok(pdf::design_pdf(title, (page.width, page.height), &page.marks, &pages, page.printer_margin))
}

/// "1 page", "3 pages".
pub fn page_count(n: usize) -> String {
    if n == 1 { "1 page".to_owned() } else { format!("{n} pages") }
}

/// The job for a design, a stage for each step. One that prints is cut where it printed: the
/// cutter finds the marks first, and the calibration is applied, as for card sheets. One that
/// doesn't is cut from the mat's corner.
pub fn job(design: &Design, layout: &LayoutSettings, settings: &CutSettings) -> Result<Vec<Stage>, String> {
    let n = pages::count(design);
    if n > 1 {
        return Err(format!("This design prints on {}: cut them a page at a time.", page_count(n)));
    }
    let cut_as = mirror::as_cut(design);
    if !prints(design) {
        return cut::job(&cut_as, settings);
    }
    let page = check(design, layout)?;
    let mut stages = cut::job(&cut_as, settings)?;
    for stage in &mut stages {
        cutpaths::to_cutter_coords(&stage.job.paths, &page.marks, &settings.correction()).map_err(|e| e.to_string())?;
        stage.job.marks = Some(page.marks);
    }
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::{self, DryRunTransport};
    use crate::design::{Kind, Material, Shape};

    fn letter() -> Design {
        Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() }
    }

    fn add(d: &mut Design, kind: Kind, at: Point, print: bool) -> u64 {
        d.add(Shape { print, ..Shape::new(kind, at) })
    }

    fn square(size: f64) -> Kind {
        Kind::Rect { w: size, h: size, corner: 0.0 }
    }

    #[test]
    fn a_design_that_prints_is_not_cut_from_the_roll() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        add(&mut d, square(20.0), (100.0, 100.0), true);
        d.mat = crate::cutter::gpgl::Mat::None;
        let err = page(&d, &layout).unwrap_err();
        assert!(err.contains("not from the roll"), "{err}");
        assert!(check_cut(&d, &layout).is_err() && job(&d, &layout, &CutSettings::default()).is_err());
    }

    #[test]
    fn the_page_is_the_material_with_marks_round_it() {
        let layout = LayoutSettings::default();
        let p = page(&letter(), &layout).unwrap();
        assert_eq!((p.paper.key, p.landscape), ("letter", false));
        assert_eq!((p.marks.x, p.marks.y), (8.0, 8.0));
        assert!((p.marks.right() - (215.9 - 8.0)).abs() < 1e-9 && (p.marks.bottom() - (279.4 - 8.0)).abs() < 1e-9);
        assert_eq!(p.marks.length, REG_LENGTH_MAX_MM);
        let a4 = Design { material: Material { w: 297.0, h: 210.0 }, ..Design::default() };
        let p = page(&a4, &layout).unwrap();
        assert_eq!((p.paper.key, p.landscape, p.label().as_str()), ("a4", true, "A4 landscape"));
        let err = page(&Design::default(), &layout).unwrap_err();
        assert!(err.contains("Letter, A4 or Legal"), "the 12 × 12 in material isn't printer paper: {err}");
        let legal_across = Design { material: Material { w: 355.6, h: 215.9 }, ..Design::default() };
        assert!(page(&legal_across, &layout).unwrap_err().contains("too wide"));
    }

    #[test]
    fn printed_shapes_stay_inside_the_marks_and_clear_of_them() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        let id = add(&mut d, square(40.0), (100.0, 100.0), true);
        add(&mut d, Kind::Ellipse { w: 10.0, h: 10.0 }, (100.0, 150.0), false);
        assert!(check(&d, &layout).is_ok());
        // Past the marks.
        d.get_mut(id).unwrap().x = 20.0;
        assert!(check(&d, &layout).unwrap_err().contains("prints outside the registration marks"));
        // Inside the marks, but over the square in the top-left corner and its clear space.
        let s = d.get_mut(id).unwrap();
        (s.x, s.y) = (30.0, 30.0);
        assert!(check(&d, &layout).unwrap_err().contains("over a registration mark"));
        // A circle whose box reaches the clear space but whose outline stays out of it.
        let s = d.get_mut(id).unwrap();
        s.kind = Kind::Ellipse { w: 40.0, h: 40.0 };
        (s.x, s.y) = (8.0 + 5.0 + 2.0 + 15.0, 8.0 + 5.0 + 2.0 + 15.0);
        assert!(check(&d, &layout).is_ok(), "{:?}", check(&d, &layout));
        // Shapes that are only cut still have to be inside the marks.
        let cut_only = add(&mut d, square(10.0), (4.0, 140.0), false);
        assert!(check(&d, &layout).unwrap_err().contains("where the cutter can't reach"));
        d.get_mut(cut_only).unwrap().hidden = true;
        assert!(check_cut(&d, &layout).is_ok());
    }

    #[test]
    fn only_printed_shapes_are_drawn_and_never_over_the_marks() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        add(&mut d, square(40.0), (60.0, 60.0), true);
        add(&mut d, square(40.0), (150.0, 60.0), false);
        let line = add(&mut d, Kind::Line { length: 40.0 }, (100.0, 200.0), true);
        assert!(!printed(&d).any(|s| s.id == line), "a line has no inside to print");
        let p = page(&d, &layout).unwrap();
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = render(&d, &p, 216, 280, &at).unwrap();
        let alpha = |x: u32, y: u32| px.pixel(x, y).map_or(0, |c| c.alpha());
        assert_eq!(alpha(60, 60), 255, "the printed square");
        assert_eq!(alpha(150, 60), 0, "the square that's only cut");
        // A printed shape over the whole page still leaves the marks' corner clear.
        let mut d = letter();
        add(&mut d, square(400.0), (100.0, 100.0), true);
        let px = render(&d, &p, 216, 280, &at).unwrap();
        let alpha = |x: u32, y: u32| px.pixel(x, y).map_or(0, |c| c.alpha());
        assert_eq!(alpha(100, 100), 255);
        assert_eq!(alpha(10, 10), 0, "the top-left mark");
        assert_eq!(alpha(4, 100), 0, "outside the marks");
    }

    #[test]
    fn the_print_image_is_at_print_resolution_where_the_shapes_are() {
        let layout = LayoutSettings::default();
        let mut d = Design { bleed: 0.0, ..letter() };
        add(&mut d, square(25.4), (50.0, 60.0), true);
        let p = page(&d, &layout).unwrap();
        let (px, place) = image(&d, &p, DPI).unwrap();
        assert!((300..=302).contains(&px.width()) && (300..=302).contains(&px.height()), "{} × {}", px.width(), px.height());
        assert!(place.x0 <= 37.3 && place.x0 > 37.2 && place.y0 <= 47.3 && place.y0 > 47.2, "{place:?}");
        let middle = px.pixel(px.width() / 2, px.height() / 2).unwrap();
        assert_eq!(middle.alpha(), 255);
        let rgb = on_white(&px);
        assert_eq!(rgb.len() as u32, px.width() * px.height() * 3);
        assert!(image(&letter(), &p, DPI).is_none(), "nothing prints");
    }

    #[test]
    fn the_pdf_has_the_page_the_picture_and_the_marks() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        add(&mut d, Kind::Heart { w: 50.0, h: 45.0 }, (100.0, 120.0), true);
        let bytes = pdf(&d, &layout, "Hearts").unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.starts_with("%PDF-"));
        assert!(text.contains("/Count 1"));
        assert!(text.contains("/MediaBox [0 0 612 792]"), "Letter portrait");
        assert_eq!(text.matches("/Subtype /Image").count(), 1);
        let (px, _) = image(&d, &page(&d, &layout).unwrap(), DPI).unwrap();
        assert!((613..=616).contains(&px.width()), "50 mm at 300 dpi, and 1 mm of bleed each side: {}", px.width());
        assert!(text.contains("/FlateDecode") && text.contains(&format!("/Width {}", px.width())));
        // The five filled rectangles of the marks: the square and two arms of each bracket.
        let marks = page(&d, &layout).unwrap().marks;
        let k = 72.0 / 25.4;
        let rects: Vec<Vec<f64>> =
            text.lines().filter_map(|l| l.strip_suffix(" re")).map(|l| l.split(' ').filter_map(|n| n.parse().ok()).collect()).collect();
        assert_eq!(rects.len(), 6, "the picture's edge and the five pieces of the marks: {rects:?}");
        let near = |a: &[f64], b: [f64; 4]| a.len() == 4 && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01);
        let square = [marks.x * k, (279.4 - marks.y - 5.0) * k, 5.0 * k, 5.0 * k];
        assert!(rects.iter().any(|r| near(r, square)), "the square in the top-left corner: {rects:?}");
        let (_, place) = image(&d, &page(&d, &layout).unwrap(), DPI).unwrap();
        let picture = [place.x0 * k, (279.4 - place.y1) * k, place.w() * k, place.h() * k];
        assert!(rects.iter().any(|r| near(r, picture)), "the picture where the heart is: {rects:?}");
        assert!(text.contains("Hearts - Letter portrait - print at 100%"));
        // Nothing to print, or the wrong paper: refused.
        assert!(pdf(&letter(), &layout, "x").unwrap_err().contains("Nothing in this design prints"));
        let mut wrong = d.clone();
        wrong.material = Material::default();
        assert!(pdf(&wrong, &layout, "x").is_err());
    }

    #[test]
    fn a_printed_design_is_cut_where_it_printed() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        add(&mut d, square(20.0), (60.0, 70.0), true);
        let settings = CutSettings { passes: 1, overcut_mm: 0.0, offset_x_mm: 0.5, offset_y_mm: -0.25, ..CutSettings::default() };
        let stages = job(&d, &layout, &settings).unwrap();
        let [stage] = stages.as_slice() else { panic!("one stage: {stages:?}") };
        let job = &stage.job;
        let marks = job.marks.unwrap();
        assert_eq!((marks.x, marks.y), (8.0, 8.0));
        // On the page, the outline starts at the middle of the square's top edge.
        assert_eq!(job.paths[0].first(), Some(&(60.0, 60.0)));
        // In the cutter's coordinates, from the square mark, with the calibration on.
        let c = cutpaths::to_cutter_coords(&job.paths, &marks, &settings.correction()).unwrap();
        assert_eq!(c[0][0], (60.0 - 8.0 + 0.5, 60.0 - 8.0 - 0.25));
        let mut t = DryRunTransport::new();
        cutter::run_job(&mut t, job, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert!(sent.contains("TB123,") && sent.contains("TB52,2"), "the marks are read");
        let start = format!("\x03M{},{}\x03", crate::cutter::gpgl::units(51.75), crate::cutter::gpgl::units(52.5));
        assert!(sent.contains(&start), "{start:?} in {sent}");
        // A design that doesn't print is cut from the mat's corner, as before.
        let mut plain = d.clone();
        plain.shapes[0].print = false;
        assert!(super::job(&plain, &layout, &settings).unwrap().iter().all(|s| s.job.marks.is_none()));
    }

    /// The rectangles a PDF fills, in points.
    fn filled_rects(text: &str) -> Vec<Vec<f64>> {
        text.lines().filter_map(|l| l.strip_suffix(" re")).map(|l| l.split(' ').filter_map(|n| n.parse().ok()).collect()).collect()
    }

    #[test]
    fn every_page_prints_in_one_go_with_its_own_marks_and_only_its_pieces() {
        let layout = LayoutSettings::default();
        let mut d = Design { pages: 3, ..letter() };
        let along = pages::pitch(&d);
        add(&mut d, square(30.0), (60.0, 60.0), true);
        // Nothing on the second page; a heart on the third.
        add(&mut d, Kind::Heart { w: 40.0, h: 40.0 }, (2.0 * along + 150.0, 200.0), true);
        assert!(check(&d, &layout).is_ok(), "{:?}", check(&d, &layout));
        let bytes = pdf(&d, &layout, "Two").unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Count 2"), "the empty page isn't printed");
        assert_eq!(text.matches("/Subtype /Image").count(), 2);
        assert!(text.contains("Two - page 1 of 3 - Letter portrait") && text.contains("Two - page 3 of 3 - Letter portrait"));
        // Each page's marks, and its picture where its own piece is on it.
        let rects = filled_rects(&text);
        assert_eq!(rects.len(), 2 * 6, "on each page, the picture's edge and the five pieces of the marks: {rects:?}");
        let k = 72.0 / 25.4;
        let page = page(&d, &layout).unwrap();
        for (n, (x, y)) in [(0, (60.0, 60.0)), (2, (150.0, 200.0))] {
            let on = pages::on_page(&d, n).unwrap();
            assert_eq!(on.shapes.len(), 1);
            let (_, place) = image(&on, &page, DPI).unwrap();
            assert!(place.contains((x, y)) && place.w() < 45.0, "page {n}'s piece alone: {place:?}");
            let picture = [place.x0 * k, (279.4 - place.y1) * k, place.w() * k, place.h() * k];
            assert!(rects.iter().any(|r| r.len() == 4 && r.iter().zip(picture).all(|(a, b)| (a - b).abs() < 0.01)), "{picture:?} in {rects:?}");
        }
        // One page alone, or a page that isn't there.
        let third = String::from_utf8_lossy(&pdf_of(&d, &layout, "Two", Some(2)).unwrap()).into_owned();
        assert!(third.contains("/Count 1") && third.contains("page 3 of 3"));
        assert!(pdf_of(&d, &layout, "Two", Some(1)).unwrap_err().contains("nothing on page 2"));
        assert!(pdf_of(&d, &layout, "Two", Some(5)).unwrap_err().contains("no page 6"));
    }

    #[test]
    fn each_page_is_cut_on_its_own_where_it_printed() {
        let layout = LayoutSettings::default();
        let settings = CutSettings { passes: 1, overcut_mm: 0.0, ..CutSettings::default() };
        let mut d = Design { pages: 2, ..letter() };
        let along = pages::pitch(&d);
        add(&mut d, square(20.0), (60.0, 70.0), true);
        add(&mut d, square(20.0), (along + 150.0, 200.0), true);
        add(&mut d, Kind::Ellipse { w: 10.0, h: 10.0 }, (along + 100.0, 100.0), false);
        let err = job(&d, &layout, &settings).unwrap_err();
        assert!(err.contains("a page at a time"), "{err}");
        assert!(check_cut(&d, &layout).is_ok());
        let second = pages::on_page(&d, 1).unwrap();
        let stages = job(&second, &layout, &settings).unwrap();
        let paths: Vec<_> = stages.iter().flat_map(|s| s.job.paths.iter()).collect();
        assert_eq!(paths.len(), 2, "its square and its circle, not the first page's square");
        assert!(stages.iter().all(|s| s.job.marks == Some(page(&d, &layout).unwrap().marks)), "found by its own marks");
        assert!(paths.iter().flat_map(|p| p.iter()).all(|q| q.0 > 90.0 && q.0 < 165.0), "where they are on the page: {paths:?}");
        // Something on the second page past its marks: the page says which.
        let id = add(&mut d, square(20.0), (along + 5.0, 150.0), true);
        assert!(check(&d, &layout).unwrap_err().starts_with("Page 2: "));
        // Something only cut, on a page with nothing printed: no marks to cut it by.
        d.get_mut(id).unwrap().x = 2.0 * along + 100.0;
        d.get_mut(id).unwrap().print = false;
        d.pages = 3;
        assert!(check(&d, &layout).unwrap_err().contains("Nothing prints on page 3"));
    }

    #[test]
    fn a_design_saved_before_pages_prints_and_cuts_as_it_did() {
        let layout = LayoutSettings::default();
        let mut d = letter();
        add(&mut d, square(20.0), (60.0, 70.0), true);
        let json = serde_json::to_string(&d).unwrap();
        assert!(!json.contains("\"pages\""), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!((back.pages, pages::count(&back)), (1, 1));
        assert_eq!(serde_json::to_string(&back).unwrap(), json);
        let text = String::from_utf8_lossy(&pdf(&back, &layout, "Old").unwrap()).into_owned();
        assert!(text.contains("/Count 1") && text.contains("Old - Letter portrait - print at 100%"));
        assert_eq!(job(&back, &layout, &CutSettings::default()).unwrap().len(), 1);
        // Given pages, they save.
        let paged = Design { pages: 2, ..back };
        assert!(serde_json::to_string(&paged).unwrap().contains("\"pages\":2"));
    }

    #[test]
    fn the_print_setting_saves_only_when_its_on() {
        let mut d = letter();
        add(&mut d, square(20.0), (60.0, 70.0), true);
        add(&mut d, square(20.0), (90.0, 70.0), false);
        let json = serde_json::to_string(&d).unwrap();
        assert_eq!(json.matches("\"print\":true").count(), 1);
        assert!(!json.contains("\"print\":false"));
        let back: Design = serde_json::from_str(&json).unwrap();
        assert!(back.shapes[0].print && !back.shapes[1].print);
    }
}
