//! Sticker sheets: each printed shape gets a border round it, printed with it, and is
//! kiss-cut round the border, through the sticker but not its backing. Then, if you like,
//! the sheet is cut right out round them all; or each sticker is cut right out instead.
//! The kiss cut has blade settings of its own, lighter than the cut right through, which
//! uses the Cut step's.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::geom::{self, Bounds, Point, Poly};
use super::{Design, Shape, cut, mirror, print, trace};
use crate::cutpaths;
use crate::cutter::Stage;
use crate::cutter::gpgl::CutSettings;
use crate::layout::LayoutSettings;

/// What's cut after the stickers' outlines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sheet {
    /// Each sticker kiss-cut, the sheet left whole.
    #[default]
    Kiss,
    /// Each sticker kiss-cut, then the sheet cut out round them all.
    Around,
    /// Each sticker cut right out, backing and all.
    Through,
}

impl Sheet {
    pub const ALL: [Sheet; 3] = [Sheet::Kiss, Sheet::Around, Sheet::Through];

    pub fn label(self) -> &'static str {
        match self {
            Sheet::Kiss => "Kiss-cut",
            Sheet::Around => "Kiss-cut, cut the sheet out",
            Sheet::Through => "Cut right out",
        }
    }
}

/// The kiss cut's blade settings: through the sticker, not its backing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kiss {
    pub force: u32,
    pub speed: u32,
    /// AutoBlade depth.
    pub depth: u32,
    pub passes: u32,
}

impl Default for Kiss {
    fn default() -> Self {
        // Sticker paper's usual: a shallow blade, light and slow, once round.
        Self { force: 10, speed: 5, depth: 2, passes: 1 }
    }
}

/// A design made into a sticker sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stickers {
    /// How far the border reaches past each printed shape, in millimetres. Nothing, and
    /// it's cut on the shape's own edge.
    pub border: f64,
    pub border_colour: [u8; 3],
    pub sheet: Sheet,
    /// Room left round the stickers when the sheet's cut out round them.
    pub margin: f64,
    pub kiss: Kiss,
    /// Room between copies when the page is filled with them.
    pub gap: f64,
}

impl Default for Stickers {
    fn default() -> Self {
        Self { border: 3.0, border_colour: [255, 255, 255], sheet: Sheet::Kiss, margin: 5.0, kiss: Kiss::default(), gap: 2.0 }
    }
}

/// The most a border reaches, in millimetres.
pub const MAX_BORDER: f64 = 20.0;

/// The design's sticker settings, when it's a sticker sheet with something printed.
pub fn active(design: &Design) -> Option<&Stickers> {
    design.stickers.as_ref().filter(|_| print::prints(design))
}

/// A border's outline, traced once for each shape and size and moved to where it is:
/// copies of a sticker share one, so they print and cut alike.
pub fn border(shape: &Shape, border: f64) -> Vec<Poly> {
    if border <= 0.0 {
        return shape.polys();
    }
    static CACHE: OnceLock<Mutex<HashMap<String, Vec<Poly>>>> = OnceLock::new();
    let at_origin = Shape { id: 0, name: String::new(), x: 0.0, y: 0.0, group: None, locked: false, print: true, ..shape.clone() };
    let key = format!("{}|{}", serde_json::to_string(&at_origin).unwrap_or_default(), border.to_bits());
    let cache = CACHE.get_or_init(Mutex::default);
    let traced = match cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        Some(p) => p,
        None => {
            let p = trace::outline(&[&at_origin], border);
            if let Ok(mut c) = cache.lock() {
                if c.len() > 512 {
                    c.clear();
                }
                c.insert(key, p.clone());
            }
            p
        }
    };
    traced.into_iter().map(|p| Poly { pts: p.pts.iter().map(|&(x, y)| (x + shape.x, y + shape.y)).collect(), ..p }).collect()
}

/// The design as it's cut: each printed shape's outline swapped for its border's.
pub fn cut_design(design: &Design) -> Design {
    let mut d = design.clone();
    let Some(st) = active(design) else { return d };
    let printed: Vec<u64> = print::printed(design).map(|s| s.id).collect();
    for s in d.shapes.iter_mut().filter(|s| printed.contains(&s.id)) {
        let outline = border(s, st.border);
        let path = Shape::from_path(&geom::from_polys(&outline), &s.name);
        (s.kind, s.x, s.y, s.rotation, s.sx, s.sy) = (path.kind, path.x, path.y, 0.0, 1.0, 1.0);
        // The border is traced round the shape as it shows, warp and hidden pieces and all.
        s.parts.clear();
        s.made_from.clear();
        s.left_out.clear();
        s.warp = None;
        s.pattern = None;
    }
    d
}

/// The outline the sheet is cut out along: round every cut, `margin` out, inside the marks.
/// In the page's own place, mirrored or not.
fn sheet_outline(cut_as: &Design, page: &print::Page, margin: f64) -> Option<Poly> {
    let b = Bounds::of_points(cut::pieces(cut_as).iter().flat_map(|p| p.poly.pts.iter()))?;
    let a = page.area();
    let b = b.expand(margin);
    let b = Bounds::new(b.x0.max(a.x0), b.y0.max(a.y0), b.x1.min(a.x1), b.y1.min(a.y1));
    let r = margin.clamp(0.0, 5.0).min(b.w() / 2.0).min(b.h() / 2.0);
    let rect = geom::transform(&geom::rect(b.w(), b.h(), r), &geom::Affine::translate(b.center().0, b.center().1));
    geom::flatten(&rect, geom::TOLERANCE_MM).into_iter().next()
}

/// Everything that's cut, in order, as one design to show on the mat: the stickers, then
/// the sheet round them. Mirrored when the cut is.
pub fn as_cut(design: &Design, layout: &LayoutSettings) -> Design {
    let Some(st) = active(design) else { return mirror::as_cut(design).into_owned() };
    let mut d = mirror::as_cut(&cut_design(design)).into_owned();
    if st.sheet == Sheet::Around
        && let Ok(page) = print::page(design, layout)
        && let Some(outline) = sheet_outline(&d, &page, st.margin)
    {
        let mut s = Shape::from_path(&geom::from_polys(&[outline]), "Sheet");
        s.id = d.new_id();
        d.shapes.push(s);
    }
    d
}

/// The blade settings for the kiss cut: the Cut step's, lighter.
pub fn kiss_settings(st: &Stickers, full: &CutSettings) -> CutSettings {
    CutSettings { force: st.kiss.force, speed: st.kiss.speed, depth: st.kiss.depth, passes: st.kiss.passes, ..full.clone() }
}

/// The job for a design, in stages. A sticker sheet's stickers are kiss-cut with the kiss
/// settings, then the sheet is cut out round them with the Cut step's (stages of their own:
/// the cutter finds the marks again); or each is cut right out.
pub fn jobs(design: &Design, layout: &LayoutSettings, full: &CutSettings) -> Result<Vec<Stage>, String> {
    let Some(st) = active(design) else { return print::job(design, layout, full) };
    let cut = cut_design(design);
    match st.sheet {
        Sheet::Through => print::job(&cut, layout, full),
        Sheet::Kiss => Ok(kissing(print::job(&cut, layout, &kiss_settings(st, full))?)),
        Sheet::Around => {
            let mut stages = kissing(print::job(&cut, layout, &kiss_settings(st, full))?);
            let page = print::page(design, layout)?;
            let outline = sheet_outline(&mirror::as_cut(&cut), &page, st.margin).ok_or("There's no sticker to cut the sheet out round.")?;
            let mut sheet = Design {
                shapes: Vec::new(),
                mirror_cut: false,
                mirror_print: false,
                stickers: None,
                weeding: Default::default(),
                tiling: Default::default(),
                ..design.clone()
            };
            sheet.add(Shape::from_path(&geom::from_polys(&[outline]), "Sheet"));
            for mut stage in cut::job(&sheet, full)? {
                cutpaths::to_cutter_coords(&stage.job.paths, &page.marks, &full.correction()).map_err(|e| e.to_string())?;
                stage.job.marks = Some(page.marks);
                stage.doing = "Cutting the sheet out".to_owned();
                stages.push(stage);
            }
            Ok(stages)
        }
    }
}

/// The kiss cut's stages, told apart from cutting right through.
fn kissing(mut stages: Vec<Stage>) -> Vec<Stage> {
    for stage in &mut stages {
        if stage.doing == cut::Step::Cut.doing() {
            stage.doing = "Kiss-cutting the stickers".to_owned();
        }
    }
    stages
}

/// Fill the page they're on with copies of the shapes (and those grouped with them), in
/// rows, `gap` apart (borders and all), clear of the marks. The shapes go first, in the
/// top-left. Returns them and their copies.
pub fn fill(design: &mut Design, layout: &LayoutSettings, ids: &[u64], gap: f64) -> Result<Vec<u64>, String> {
    let page = print::page(design, layout)?;
    let unit = design.with_groups(ids);
    let grow = design.stickers.as_ref().map_or(0.0, |s| s.border.max(0.0));
    let b = design.bounds(&unit).ok_or("Select the sticker to fill the page with.")?.expand(grow);
    let a = page.area().expand(-0.5);
    let (cw, ch) = (b.w() + gap.max(0.0), b.h() + gap.max(0.0));
    let cols = ((a.w() + gap.max(0.0)) / cw).floor().max(0.0) as usize;
    let rows = ((a.h() + gap.max(0.0)) / ch).floor().max(0.0) as usize;
    if cols == 0 || rows == 0 {
        return Err("It's too big to fit inside the registration marks. Make it smaller.".into());
    }
    // Centred in the room there is.
    let x0 = a.x0 + (a.w() - (cols as f64 * cw - gap.max(0.0))) / 2.0;
    let y0 = a.y0 + (a.h() - (rows as f64 * ch - gap.max(0.0))) / 2.0;
    let zones = page.clear_zones();
    let w = design.material.w;
    let mirrored = mirror::print_mirrored(design);
    let clear = |c: &Bounds| {
        let flipped = Bounds::new(w - c.x1, c.y0, w - c.x0, c.y1);
        !zones.iter().any(|z| c.intersects(z) || (mirrored && flipped.intersects(z)))
    };
    let cells: Vec<Point> = (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (x0 + c as f64 * cw, y0 + r as f64 * ch)))
        .filter(|&(x, y)| clear(&Bounds::new(x, y, x + b.w(), y + b.h())))
        .collect();
    let Some(&(fx, fy)) = cells.first() else { return Err("There's no room clear of the registration marks. Make it smaller.".into()) };
    // On the page it's on, when there are several.
    let along = unit.first().map_or(0.0, |id| super::pages::offset(design, super::pages::page_of(design, *id)));
    design.move_by(&unit, fx + along - b.x0, fy - b.y0);
    let mut out = unit.clone();
    for &(x, y) in cells.iter().skip(1) {
        let copies = design.duplicate(&unit, 0.0);
        design.move_by(&copies, x - fx, y - fy);
        out.extend(copies);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutter::{self, CutJob, DryRunTransport};
    use crate::design::render::Placement;
    use crate::design::{Kind, Material};

    fn sheet() -> (Design, u64) {
        let mut d = Design { material: Material { w: 215.9, h: 279.4 }, ..Design::default() };
        let id = d.add(Shape { print: true, ..Shape::new(Kind::Rect { w: 30.0, h: 20.0, corner: 0.0 }, (60.0, 60.0)) });
        d.stickers = Some(Stickers::default());
        (d, id)
    }

    fn settings() -> CutSettings {
        CutSettings { force: 30, speed: 10, depth: 7, passes: 2, overcut_mm: 0.0, ..CutSettings::default() }
    }

    #[test]
    fn each_sticker_is_kiss_cut_round_its_border_with_the_kiss_settings() {
        let (d, _) = sheet();
        let layout = LayoutSettings::default();
        let jobs: Vec<CutJob> = jobs(&d, &layout, &settings()).unwrap().into_iter().map(|s| s.job).collect();
        assert_eq!(jobs.len(), 1);
        let job = &jobs[0];
        assert_eq!((job.settings.force, job.settings.speed, job.settings.depth, job.settings.passes), (10, 5, 2, 1));
        assert_eq!(job.settings.blade_offset_mm, settings().blade_offset_mm, "the rest as the Cut step has it");
        assert!(job.marks.is_some(), "found by the marks, where it printed");
        assert_eq!(job.paths.len(), 1);
        let b = Bounds::of_points(&job.paths[0]).unwrap();
        for (got, want) in [(b.x0, 42.0), (b.y0, 47.0), (b.x1, 78.0), (b.y1, 73.0)] {
            assert!((got - want).abs() < 0.1, "3 mm out all round: {b:?}");
        }
        // In the cutter's own units, from the marks: as the cutter gets it.
        let mut t = DryRunTransport::new();
        cutter::run_job(&mut t, job, &std::sync::atomic::AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert!(sent.contains("FX10,1") && sent.contains("!5,1") && sent.contains("TF2,1"), "the kiss settings are sent: {sent}");
        assert!(sent.contains("TB123"), "and the marks looked for");
    }

    #[test]
    fn the_sheet_is_cut_out_round_them_all_after_with_the_full_settings() {
        let (mut d, id) = sheet();
        d.add(Shape { print: true, ..Shape::new(Kind::Ellipse { w: 20.0, h: 20.0 }, (120.0, 100.0)) });
        if let Some(st) = &mut d.stickers {
            st.sheet = Sheet::Around;
        }
        let layout = LayoutSettings::default();
        let jobs: Vec<CutJob> = jobs(&d, &layout, &settings()).unwrap().into_iter().map(|s| s.job).collect();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].settings.force, 10);
        assert_eq!(jobs[0].paths.len(), 2, "two stickers, once round each");
        let full = &jobs[1];
        assert_eq!((full.settings.force, full.settings.passes), (30, 2));
        assert_eq!(full.marks, jobs[0].marks, "it finds the same marks again");
        assert_eq!(full.paths.len(), 2, "once round, twice over");
        let b = Bounds::of_points(&full.paths[0]).unwrap();
        // Round the borders (42..133, 47..113), 5 mm out.
        for (got, want) in [(b.x0, 37.0), (b.y0, 42.0), (b.x1, 138.0), (b.y1, 118.0)] {
            assert!((got - want).abs() < 0.2, "{b:?}");
        }
        // Shown on the mat in the same order: the stickers first, the sheet last.
        let shown = as_cut(&d, &layout);
        let order = cut::order(cut::pieces(&shown));
        assert_eq!(order.last().map(|p| shown.get(p.shape).unwrap().name.as_str()), Some("Sheet"));
        assert!(order.iter().any(|p| p.shape == id));
        // Cut right out instead: one job, the full settings, round the borders.
        if let Some(st) = &mut d.stickers {
            st.sheet = Sheet::Through;
        }
        let through: Vec<CutJob> = super::jobs(&d, &layout, &settings()).unwrap().into_iter().map(|s| s.job).collect();
        assert_eq!(through.len(), 1);
        assert_eq!((through[0].settings.force, through[0].paths.len()), (30, 4));
    }

    #[test]
    fn the_border_prints_under_the_sticker_in_its_colour() {
        let (mut d, id) = sheet();
        if let Some(st) = &mut d.stickers {
            st.border_colour = [0, 0, 200];
        }
        let [r, g, b] = d.get(id).unwrap().colour;
        let layout = LayoutSettings::default();
        let page = print::page(&d, &layout).unwrap();
        let at = Placement { scale: 1.0, origin: (0.0, 0.0) };
        let px = print::render(&d, &page, 216, 280, &at).unwrap();
        let rgb = |x: u32, y: u32| {
            let c = px.pixel(x, y).unwrap().demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        };
        assert_eq!(rgb(60, 60), [r, g, b, 255], "the sticker over its border");
        assert_eq!(rgb(43, 60), [0, 0, 200, 255], "the border");
        assert_eq!(rgb(40, 60)[3], 0, "and nothing past it");
        // Not a sticker sheet: no border.
        d.stickers = None;
        let px = print::render(&d, &page, 216, 280, &at).unwrap();
        assert_eq!(px.pixel(43, 60).unwrap().alpha(), 0);
    }

    #[test]
    fn copies_fill_the_page_clear_of_the_marks() {
        let (mut d, id) = sheet();
        let layout = LayoutSettings::default();
        let ids = fill(&mut d, &layout, &[id], 2.0).unwrap();
        // 36 × 26 with borders, 2 mm apart, inside the marks (about 200 × 263 mm).
        assert!(ids.len() >= 30, "{}", ids.len());
        assert_eq!(ids.first(), Some(&id), "the sticker itself goes first");
        assert_eq!(d.shapes.len(), ids.len());
        let page = print::page(&d, &layout).unwrap();
        assert!(print::check(&cut_design(&d), &layout).is_ok(), "every border inside the marks and clear of them");
        // None overlap, borders and all.
        let boxes: Vec<Bounds> = d.shapes.iter().map(|s| s.bounds().unwrap().expand(3.0)).collect();
        for (i, a) in boxes.iter().enumerate() {
            for b in boxes.iter().skip(i + 1) {
                assert!(!(a.x0 < b.x1 - 1e-6 && b.x0 < a.x1 - 1e-6 && a.y0 < b.y1 - 1e-6 && b.y0 < a.y1 - 1e-6), "{a:?} {b:?}");
            }
        }
        assert!(page.area().contains_bounds(&boxes[0]));
        // Too big to fit.
        let (mut d, id) = sheet();
        d.get_mut(id).unwrap().set_size(260.0, 260.0);
        assert!(fill(&mut d, &layout, &[id], 2.0).is_err());
    }

    #[test]
    fn copies_share_one_border() {
        let (d, id) = sheet();
        let s = d.get(id).unwrap();
        let moved = Shape { x: s.x + 33.3, ..s.clone() };
        let (a, b) = (border(s, 3.0), border(&moved, 3.0));
        assert_eq!(a.len(), b.len());
        for (p, q) in a[0].pts.iter().zip(&b[0].pts) {
            assert!((q.0 - p.0 - 33.3).abs() < 1e-9 && (q.1 - p.1).abs() < 1e-9);
        }
        assert_eq!(border(s, 0.0), s.polys(), "no border: its own edge");
    }

    #[test]
    fn sticker_settings_save_only_when_its_a_sticker_sheet() {
        let (mut d, _) = sheet();
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"stickers\":{\"border\":3.0"), "{json}");
        let back: Design = serde_json::from_str(&json).unwrap();
        assert_eq!(back.stickers, d.stickers);
        d.stickers = None;
        assert!(!serde_json::to_string(&d).unwrap().contains("stickers"));
        // Settings left out come back as they were.
        let partial: Stickers = serde_json::from_str("{\"border\": 1.5}").unwrap();
        assert_eq!(partial, Stickers { border: 1.5, ..Stickers::default() });
    }
}
