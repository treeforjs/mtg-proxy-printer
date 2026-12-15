//! Laying a design out on the material: nesting shapes close together to save it, and
//! cutting a design bigger than the material in tiles.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Painter, Rect, RichText, Stroke, StrokeKind, Ui, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::super::jobs::Msg;
use super::Mapping;
use super::panel::{length, note, row};
use crate::cutter::Stage;
use crate::cutter::gpgl::CutSettings;
use crate::design::cut::{self, Piece};
use crate::design::geom::Point;
use crate::design::nest::{self, Report, Turns};
use crate::design::tile::{self, Join, Layout};
use crate::design::weed;
use crate::design::{Design, MM_PER_INCH, distance_text};

/// The background job that nests a design.
pub const NEST_JOB: &str = "Nesting";
/// The tile grid is content, drawn the same in every appearance.
const TILE_EDGE: Color32 = Color32::from_rgb(0x5C, 0x6B, 0x73);
const OVERLAP: Color32 = Color32::from_rgba_premultiplied(0x0E, 0x11, 0x12, 0x1C);

/// How far the view reaches: the mat, every tile when the design is cut in tiles, and every
/// page's mat when it prints on several.
pub(super) fn extent(design: &Design) -> (f64, f64) {
    let (w, h) = design.mat_size();
    let pages = crate::design::pages::count(design);
    let w = w + crate::design::pages::offset(design, pages.saturating_sub(1));
    tile::tiles(design).iter().fold((w, h), |(w, h), t| (w.max(t.rect.x1), h.max(t.rect.y1)))
}

fn screen(m: Mapping, r: &crate::design::geom::Bounds) -> Rect {
    Rect::from_min_max(m.pos((r.x0, r.y0)), m.pos((r.x1, r.y1)))
}

/// Each tile as material, past the mat where the design reaches.
pub(super) fn tile_material(painter: &Painter, design: &Design, m: Mapping) {
    for t in tile::tiles(design) {
        painter.rect_filled(screen(m, &t.rect), 0.0, super::MATERIAL);
    }
}

/// The tiles and what each cuts, worked out again only when the design changes.
fn cached(ui: &Ui, doc: &Doc, design: &Design) -> Arc<Layout> {
    let id = egui::Id::new(("design_tiles", doc.id));
    if let Some((revision, l)) = ui.data(|d| d.get_temp::<(u64, Arc<Layout>)>(id))
        && revision == doc.revision
    {
        return l;
    }
    let l = Arc::new(tile::layout(design));
    ui.data_mut(|d| d.insert_temp(id, (doc.revision, l.clone())));
    l
}

/// The tile to cut next: the one chosen, or else the first with something to cut.
pub(super) fn current_tile(layout: &Layout, chosen: usize) -> Option<usize> {
    let filled = layout.filled();
    if filled.contains(&chosen) { Some(chosen) } else { filled.first().copied() }
}

/// The tile grid: each tile's edge dashed and numbered, the overlaps shaded. In the Cut step
/// the tile to cut next stands out.
pub(super) fn tile_grid(ui: &Ui, painter: &Painter, doc: &Doc, design: &Design, m: Mapping, cut_step: bool, t: &Tokens) {
    let tiles = tile::tiles(design);
    if tiles.len() < 2 {
        return;
    }
    let current = if cut_step { current_tile(&cached(ui, doc, design), doc.view.tile) } else { None };
    for (i, a) in tiles.iter().enumerate() {
        for b in tiles.iter().skip(i + 1) {
            let (x0, y0, x1, y1) = (a.rect.x0.max(b.rect.x0), a.rect.y0.max(b.rect.y0), a.rect.x1.min(b.rect.x1), a.rect.y1.min(b.rect.y1));
            if x1 > x0 && y1 > y0 && (a.col == b.col || a.row == b.row) {
                painter.rect_filled(screen(m, &crate::design::geom::Bounds::new(x0, y0, x1, y1)), 0.0, OVERLAP);
            }
        }
    }
    for tile in &tiles {
        let r = screen(m, &tile.rect);
        let now = current == Some(tile.number);
        if now {
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, t.accent), StrokeKind::Inside);
        } else {
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, TILE_EDGE), 6.0, 4.0));
        }
        let (fill, ink) = if now { (t.accent, t.text_on_accent) } else { (TILE_EDGE, Color32::WHITE) };
        let galley = painter.layout_no_wrap(format!("Tile {}", tile.number), craft_ui::fonts::regular(type_size::CAPTION), ink);
        let badge = Rect::from_min_size(r.left_top() + vec2(6.0, 6.0), galley.size() + vec2(10.0, 4.0));
        painter.rect_filled(badge, CornerRadius::same(7), fill);
        painter.galley(badge.center() - galley.size() / 2.0, galley, ink);
    }
}

/// What the Cut step shows being cut, and where the blade starts: the tile to cut next, when
/// the design is cut in tiles.
pub(super) fn cut_preview(ui: &Ui, doc: &Doc, design: &Design) -> (Arc<Vec<Piece>>, Point) {
    if crate::design::pages::count(design) > 1 {
        return super::pages::cut_preview(ui, doc, design);
    }
    if !design.tiling.on {
        // As the blade cuts it: mirrored for iron-on, a sticker round its border.
        let key = (doc.revision, doc.project.layout.clone());
        let plan = super::memo(ui, ("cut_preview", doc.id), key, || cut::plan(&crate::design::sticker::as_cut(design, &doc.project.layout)));
        return (plan, (0.0, 0.0));
    }
    let (pieces, at) = tile_preview(&cached(ui, doc, design), doc.view.tile);
    (Arc::new(pieces), at)
}

/// What the tile to cut next cuts, and its corner, where the blade starts.
fn tile_preview(l: &Layout, chosen: usize) -> (Vec<Piece>, Point) {
    match current_tile(l, chosen).and_then(|n| l.tile(n).map(|t| (n, t.rect))) {
        Some((n, r)) => (l.cuts(n).to_vec(), (r.x0, r.y0)),
        None => (Vec::new(), (0.0, 0.0)),
    }
}

/// Cutting in tiles, under Mat: on or off, the overlap and how the tiles join.
pub(super) fn tiling_rows(ui: &mut Ui, doc: &mut Doc, design: &Design, now: f64, t: &Tokens) {
    let tiling = design.tiling;
    let mut on = tiling.on;
    let tip = "For a design bigger than the material: cut it a tile the size of the material at a time, to join afterwards.";
    if ui.checkbox(&mut on, "Cut in tiles").on_hover_text(tip).changed() {
        doc.edit_design("", now, |d| d.tiling.on = on);
        doc.view.fit_next = true;
    }
    if !on {
        return;
    }
    if let Some(v) = row(ui, "Overlap", t, |ui| length(ui, tiling.overlap, design.inches, 0.0)) {
        doc.edit_design("design.tile_overlap", now, |d| d.tiling.overlap = v.min(100.0));
    }
    row(ui, "Join", t, |ui| {
        let mut i = Join::ALL.iter().position(|j| *j == tiling.join).unwrap_or(0);
        let labels: Vec<&str> = Join::ALL.iter().map(|j| j.label()).collect();
        if craft_ui::segmented(ui, &mut i, &labels).on_hover_text("How the tiles' pieces are lined up and joined").changed() {
            let join = Join::ALL.get(i).copied().unwrap_or_default();
            doc.edit_design("", now, |d| d.tiling.join = join);
        }
    });
    let tiles = tile::tiles(design);
    let (cols, rows) = tiles.last().map_or((1, 1), |t| (t.col + 1, t.row + 1));
    let count = match tiles.len() {
        0 | 1 => "The design fits on one tile, the size of the material.".to_owned(),
        n => format!("{n} tiles, {cols} across and {rows} down, each the size of the material, cut one at a time in the Cut step."),
    };
    note(ui, &count, t);
    note(
        ui,
        match tiling.join {
            Join::Marks => "Numbered crosses are cut in each overlap, on both tiles: lay one tile over the other so the crosses meet.",
            Join::Tabs => {
                "A piece cut across a seam is cut cleanly along the middle of the overlap on the later tile, and keeps the rest as a glue tab on the earlier one."
            }
        },
        t,
    );
}

/// The tile being cut and how many tiles there are, when a design is cut in tiles.
type TileOf = Option<(usize, usize)>;

/// A design's cut jobs, with the document's id and the tile being cut.
type DesignJobs = (u64, Vec<Stage>, TileOf);

/// The design's job, in stages: its folds scored, then its cuts, or a sticker sheet's kiss cut
/// and then its cut right through. Found by the marks when some of it printed.
fn design_jobs(doc: &Doc, settings: &CutSettings) -> Result<(Vec<Stage>, TileOf), String> {
    let design = doc.design().ok_or_else(|| "There's no design open.".to_owned())?;
    if !design.tiling.on {
        return crate::design::sticker::jobs(design, &doc.project.layout, settings).map(|j| (j, None));
    }
    tile::check(design)?;
    let l = tile::layout(design);
    let n = current_tile(&l, doc.view.tile).ok_or_else(|| "There's nothing to cut on any tile.".to_owned())?;
    Ok((tile::job(design, settings, n)?, Some((n, l.tiles.len()))))
}

impl App {
    /// The active design's cut jobs, with the tile's number and the count of tiles when it's
    /// cut in tiles.
    pub(in crate::app) fn design_jobs(&self) -> Option<Result<DesignJobs, String>> {
        let d = self.doc().filter(|d| d.design().is_some())?;
        Some(design_jobs(d, &self.settings.cut).map(|(j, tile)| (d.id, j, tile)))
    }

    /// The Cut step's main button: the tile to cut next, when the design is cut in tiles.
    pub(in crate::app) fn design_cut_label(&self, ui: &Ui) -> String {
        let Some((d, design)) = self.doc().and_then(|d| Some((d, d.design()?))) else { return "Cut the design".into() };
        if crate::design::mats::split(design) {
            return d.cut_label();
        }
        if let Some(k) = super::pages::to_cut(d, design) {
            return format!("Cut page {}", k + 1);
        }
        if !design.tiling.on {
            return "Cut the design".into();
        }
        current_tile(&cached(ui, d, design), d.view.tile).map_or_else(|| "Cut the design".into(), |n| format!("Cut tile {n}"))
    }

    /// The Cut step's summary of a design cut in tiles: which tile is next, and its button.
    pub(in crate::app) fn tiled_cut_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let Some(d) = self.doc() else { return };
        let Some(design) = d.design().cloned() else { return };
        let l = cached(ui, d, &design);
        let chosen = d.view.tile;
        let passes = self.settings.cut.passes.max(1);
        let cutting = self.cutting();
        let (mut choose, mut cut_now) = (None, false);
        craft_ui::section(ui, "design_cut", "The design", true, |ui| {
            if let Err(e) = tile::check(&design) {
                return super::super::inspector::warning(ui, &e, t);
            }
            if crate::design::mirror::cut_mirrored(&design) {
                // Mirrored across the material, a design bigger than it would land off the mat.
                super::super::inspector::warning(
                    ui,
                    "Mirror is on, but a design cut in tiles is cut the way round it is. For iron-on, flip the shapes themselves.",
                    t,
                );
            }
            let filled = l.filled();
            let Some(current) = current_tile(&l, chosen) else { return };
            let at = filled.iter().position(|n| *n == current).unwrap_or(0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(at > 0, |ui| {
                    if craft_ui::icon_button(ui, "chevron-left", &Tip::new("The tile before"), false).clicked() {
                        choose = at.checked_sub(1).and_then(|i| filled.get(i)).copied();
                    }
                });
                ui.label(RichText::new(format!("Tile {current} of {}", l.tiles.len())).strong());
                ui.add_enabled_ui(at + 1 < filled.len(), |ui| {
                    if craft_ui::icon_button(ui, "chevron-right", &Tip::new("The tile after"), false).clicked() {
                        choose = filled.get(at + 1).copied();
                    }
                });
            });
            let pieces = l.cuts(current);
            let length: f64 = pieces.iter().map(|p| p.poly.length()).sum();
            let cuts = if pieces.len() == 1 { "1 cut".to_owned() } else { format!("{} cuts", pieces.len()) };
            let times = if passes == 1 { String::new() } else { format!(", each {passes} times") };
            note(ui, &format!("{cuts}{times}, {} in all.", distance_text(length * f64::from(passes), design.inches)), t);
            let empty = l.tiles.len() - filled.len();
            let skipped = match empty {
                0 => String::new(),
                1 => " One tile has nothing on it, so it's left out.".to_owned(),
                n => format!(" {n} tiles have nothing on them, so they're left out."),
            };
            note(ui, &format!("Put the material for tile {current} in the mat's top-left corner, where the tile's own corner goes.{skipped}"), t);
            if design.tiling.join == Join::Marks && l.marks.is_empty() && !l.seams.is_empty() {
                super::super::inspector::warning(
                    ui,
                    "The overlap is too narrow for marks, or the design fills it: line the tiles up by the shapes instead.",
                    t,
                );
            }
            ui.add_space(space::XS);
            ui.add_enabled_ui(!cutting, |ui| {
                if craft_ui::button_with_icon(ui, Some("scissors"), &format!("Cut tile {current}"), Variant::Primary).clicked() {
                    cut_now = true;
                }
            });
        });
        if let (Some(n), Some(d)) = (choose, self.doc_mut()) {
            d.view.tile = n;
        }
        if cut_now {
            self.pending.push("cut.design".into());
        }
    }

    /// A tile was cut: the next is ready, and the toast says what to load.
    pub(in crate::app) fn tile_cut(&mut self, doc: u64, tile: usize) {
        let Some(d) = self.doc_by_id(doc) else { return };
        let Some(design) = d.design() else { return };
        let l = tile::layout(design);
        let total = l.tiles.len();
        let next = l.filled().into_iter().find(|n| *n > tile);
        let unload = if design.mat == crate::cutter::gpgl::Mat::None { "Cut it off the roll below the cut" } else { "Unload the mat" };
        if let Some(n) = next {
            d.view.tile = n;
        }
        self.toasts.push(match next {
            Some(n) => Toast::success(format!("Tile {tile} of {total} cut. {unload}, then load the material for tile {n}."))
                .with_action(format!("Cut tile {n}"), "cut.design"),
            None => Toast::success(format!("Tile {tile} of {total} cut. That's every tile: join them where they overlap.")),
        });
    }

    /// Weeding, in the Cut step: a box round the design and lines through its waste, cut
    /// after the design and shown on the mat with it.
    pub(in crate::app) fn weeding_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let now = ui.input(|i| i.time);
        let Some(doc) = self.doc_mut() else { return };
        let Some(design) = doc.design().cloned() else { return };
        let w = design.weeding;
        craft_ui::section(ui, "design_weeding", "Weeding", w.on(), |ui| {
            note(ui, "For vinyl and the like: cuts in the waste round the design, so it peels off easily.", t);
            let mut boxed = w.boxed;
            let tip = "A box round the design, to lift it from the rest of the material";
            if ui.checkbox(&mut boxed, "Weeding box").on_hover_text(tip).changed() {
                doc.edit_design("", now, |d| d.weeding.boxed = boxed);
            }
            let mut lines = w.lines;
            let tip = "Lines through the waste, from the box to the design and between its pieces, so it comes off in strips";
            if ui.checkbox(&mut lines, "Weeding lines").on_hover_text(tip).changed() {
                doc.edit_design("", now, |d| d.weeding.lines = lines);
            }
            if !w.on() {
                return;
            }
            if let Some(v) = row(ui, "Margin", t, |ui| length(ui, w.margin, design.inches, 0.0)) {
                doc.edit_design("design.weed_margin", now, |d| d.weeding.margin = v.min(100.0));
            }
            if w.lines
                && let Some(v) = row(ui, "Lines apart", t, |ui| length(ui, w.spacing, design.inches, weed::CLOSEST_MM))
            {
                doc.edit_design("design.weed_spacing", now, |d| d.weeding.spacing = v.min(1000.0));
            }
            let n = weed::cuts(&design, &cut::pieces(&design)).len();
            let cuts = if n == 1 { "1 weeding cut".to_owned() } else { format!("{n} weeding cuts") };
            let reach = if w.boxed { "The box is the margin out from the design" } else { "They reach the margin out from the design" };
            note(ui, &format!("{cuts}, made after the design. {reach}, and lines stop just short of it, so they never cut into it."), t);
        });
    }
}

/// "210 mm × 180 mm from the corner, 41% of the material": how much of it the shapes take.
pub fn material_text(design: &Design, used: (f64, f64)) -> String {
    let (w, h) = used;
    let area = (design.material.w * design.material.h).max(1e-9);
    let share = (w.min(design.material.w) * h.min(design.material.h) / area * 100.0).round();
    // To the millimetre (or tenth of an inch) is near enough to judge by.
    let len = |v: f64| if design.inches { format!("{:.1} in", v / MM_PER_INCH) } else { format!("{v:.0} mm") };
    format!("{} × {} from the corner, {share}% of the material", len(w), len(h))
}

/// What a nest did, to say in a toast.
pub fn report_text(design: &Design, r: &Report) -> String {
    let pieces = |n: usize| if n == 1 { "1 piece".to_owned() } else { format!("{n} pieces") };
    let mut out = format!("Nested {}.", pieces(r.placed));
    if let Some(u) = r.used {
        out.push_str(&format!(" The design now takes {}.", material_text(design, u)));
    }
    match r.left_out {
        0 => {}
        1 => out.push_str(" 1 didn't fit, so it was left where it was."),
        n => out.push_str(&format!(" {n} didn't fit, so they were left where they were.")),
    }
    out
}

impl App {
    /// Nest the selection (or every shape) on a worker, so the window carries on meanwhile.
    pub(in crate::app) fn start_nesting(&mut self, ctx: &egui::Context) {
        if self.jobs.is_running(NEST_JOB) {
            return;
        }
        let Some(d) = self.doc().filter(|d| d.project.is_design()) else { return };
        let Some(before) = d.design().cloned() else { return };
        let (doc, sel) = (d.id, d.view.selection.clone());
        self.jobs.spawn(ctx, NEST_JOB, false, move |r| {
            r.progress("Nesting the shapes", None);
            let mut after = before.clone();
            let report = after.nest(&sel);
            r.send(Msg::Nested { doc, before: Box::new(before), after: Box::new(after), report });
            Ok(())
        });
    }

    /// A nest finished: take it, unless the design changed while it ran.
    pub(in crate::app) fn nested(&mut self, doc: u64, before: Design, after: Design, report: &Report) {
        let Some(d) = self.doc_by_id(doc) else { return };
        if d.design() != Some(&before) {
            self.toasts.push(Toast::info("The design changed while it was being nested, so nothing was moved. Nest it again."));
            return;
        }
        if report.placed == 0 {
            self.toasts.push(Toast::error("Nothing fits on the material as it is. Make the material bigger or the shapes smaller."));
            return;
        }
        let text = report_text(&after, report);
        d.edit(|p| p.design = Some(after));
        self.toasts.push(Toast::undo(text));
    }
}

/// Nesting: the spacing and turns to keep to, how much material is in use, and the button.
/// `revision`: the design's, as `design` is (an edit earlier in the frame moves the doc's on).
#[allow(clippy::too_many_arguments)]
pub fn nest_section(ui: &mut Ui, doc: &mut Doc, design: &Design, revision: u64, nesting: bool, now: f64, t: &Tokens, pending: &mut Vec<String>) {
    craft_ui::section(ui, "design_nest", "Nesting", true, |ui| {
        note(ui, "Fit shapes close together to use as little material as possible. Groups move as one, and locked shapes stay put.", t);
        ui.add_space(space::XS);
        let settings = design.nest;
        if let Some(s) = row(ui, "Spacing", t, |ui| length(ui, settings.spacing, design.inches, 0.0)) {
            doc.edit_design("design.nest_spacing", now, |d| d.nest.spacing = s.min(50.0));
        }
        row(ui, "Turns", t, |ui| {
            let mut i = Turns::ALL.iter().position(|x| *x == settings.turns).unwrap_or(1);
            let labels: Vec<&str> = Turns::ALL.iter().map(|x| x.label()).collect();
            if craft_ui::segmented(ui, &mut i, &labels).on_hover_text("How far pieces may be turned to fit better").changed() {
                let turns = Turns::ALL.get(i).copied().unwrap_or_default();
                doc.edit_design("", now, |d| d.nest.turns = turns);
            }
        });
        if crate::design::pages::count(design) > 1 {
            note(ui, "Each page's shapes are nested on their own page.", t);
        } else if let Some(u) = *super::memo(ui, ("nest_used", doc.id), revision, || nest::used(design)) {
            note(ui, &format!("In use: {}.", material_text(design, u)), t);
        }
        let label = if nesting {
            "Nesting…"
        } else if doc.view.selection.is_empty() {
            "Nest all shapes"
        } else {
            "Nest the selection"
        };
        ui.add_enabled_ui(!nesting, |ui| {
            if craft_ui::button_with_icon(ui, Some("layout-dashboard"), label, Variant::Secondary).clicked() {
                pending.push("design.nest".into());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Kind, Material, Shape};
    use egui::{Pos2, Rect, vec2};

    /// The tile badges' white numbers read on their grey (WCAG AA, 4.5:1).
    #[test]
    fn badges_can_be_read() {
        assert!(craft_ui::contrast(Color32::WHITE, TILE_EDGE) >= 4.5);
    }

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn run(ctx: &egui::Context, app: &mut App, time: &mut f64, commands: &[&str]) {
        for c in commands {
            app.pending.push((*c).into());
            frame(ctx, app, time);
        }
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(Doc::design).unwrap()
    }

    #[test]
    fn the_nest_command_spreads_shapes_out_on_a_worker() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "design.add_square", "design.add_square", "design.add_circle"]);
        // Two of the squares are a group, which keeps its shape.
        run(&ctx, &mut app, &mut time, &["design.add_square"]);
        let ids: Vec<u64> = design(&app).shapes.iter().map(|s| s.id).collect();
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                d.get_mut(ids[4]).unwrap().x += 60.0;
                d.group(&[ids[3], ids[4]]);
            });
            d.view.selection.clear();
        }
        let before = design(&app).clone();
        assert!(app.command_enabled("design.nest"));
        run(&ctx, &mut app, &mut time, &["design.nest"]);
        assert!(!app.command_enabled("design.nest"), "one nest at a time");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.jobs.is_running(NEST_JOB) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            frame(&ctx, &mut app, &mut time);
        }
        frame(&ctx, &mut app, &mut time);
        let after = design(&app).clone();
        assert_ne!(after, before);
        let boxes: Vec<_> = design(&app).units(&ids).iter().map(|u| design(&app).bounds(u).unwrap()).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.x0 >= 2.0 && a.y0 >= 2.0, "inside the material, clear of its edge: {a:?}");
            for b in boxes.iter().skip(i + 1) {
                assert!(!a.expand(0.99).intersects(&b.expand(0.99)), "{a:?} and {b:?} overlap");
            }
        }
        let gap = |d: &Design| d.get(ids[4]).unwrap().x - d.get(ids[3]).unwrap().x;
        assert!((gap(&after).abs() - 60.0).abs() < 1e-9 || (after.get(ids[4]).unwrap().y - after.get(ids[3]).unwrap().y).abs() > 59.0);
        let toasts: Vec<String> = app.toasts.items().iter().map(|t| t.message.clone()).collect();
        assert!(toasts.iter().any(|m| m.starts_with("Nested 4 pieces.") && m.contains("% of the material")), "{toasts:?}");
        run(&ctx, &mut app, &mut time, &["edit.undo"]);
        assert_eq!(design(&app), &before, "one undo puts them back");
        // A nest that comes back after the design changed is dropped.
        let doc = app.doc().unwrap().id;
        app.nested(doc, after.clone(), after, &Report { placed: 4, left_out: 0, used: None });
        assert_eq!(design(&app), &before);
    }

    #[test]
    fn reports_say_how_much_material_is_used() {
        let d = Design { material: Material { w: 200.0, h: 100.0 }, ..Design::default() };
        assert_eq!(material_text(&d, (100.0, 50.0)), "100 mm × 50 mm from the corner, 25% of the material");
        let r = Report { placed: 3, left_out: 1, used: Some((200.0, 50.0)) };
        assert_eq!(
            report_text(&d, &r),
            "Nested 3 pieces. The design now takes 200 mm × 50 mm from the corner, 50% of the material. \
             1 didn't fit, so it was left where it was."
        );
        let inches = Design { inches: true, ..d.clone() };
        assert_eq!(material_text(&inches, (101.6, 50.0)), "4.0 in × 2.0 in from the corner, 25% of the material");
        let mut e = d.clone();
        e.add(Shape::new(Kind::Rect { w: 10.0, h: 10.0, corner: 0.0 }, (10.0, 10.0)));
        assert_eq!(nest::used(&e), Some((15.0, 15.0)));
    }

    /// A design bigger than its material is cut a tile at a time, each its own job, the next
    /// tile chosen as each is done; the grid draws in every appearance and step.
    #[test]
    fn a_design_in_tiles_cuts_a_tile_at_a_time() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.pretend_cutter = true;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_square", "design.add_square", "design.add_circle"]);
        let ids: Vec<u64> = design(&app).shapes.iter().map(|s| s.id).collect();
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| {
                d.material = Material { w: 100.0, h: 80.0 };
                d.tiling.on = true;
                for (id, at) in ids.iter().zip([(30.0, 30.0), (330.0, 110.0), (95.0, 30.0)]) {
                    let s = d.get_mut(*id).unwrap();
                    (s.x, s.y) = at;
                }
            });
            d.view.selection.clear();
        }
        // An empty tile in the middle of the grid is left out.
        let layout = tile::layout(design(&app));
        let filled = layout.filled();
        assert!(filled.len() >= 3 && filled.len() < layout.tiles.len(), "{filled:?} of {}", layout.tiles.len());
        // The view reaches past the mat to the far tiles.
        assert_eq!(extent(design(&app)), (370.0, design(&app).mat_size().1));
        for appearance in [craft_ui::Appearance::Light, craft_ui::Appearance::Dark, craft_ui::Appearance::HighContrast] {
            app.settings.theme.appearance = appearance;
            run(&ctx, &mut app, &mut time, &["mode.cards", "view.fit", "mode.cut", "view.fit"]);
        }
        let total = layout.tiles.len();
        for (i, n) in filled.iter().enumerate() {
            let (pieces, start) = tile_preview(&layout, app.doc().unwrap().view.tile);
            assert_eq!(pieces, layout.cuts(*n));
            assert_eq!(start, layout.tile(*n).map(|t| (t.rect.x0, t.rect.y0)).unwrap());
            run(&ctx, &mut app, &mut time, &["cut.design"]);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while app.cutting() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
                frame(&ctx, &mut app, &mut time);
            }
            let last = app.toasts.items().last().map(|t| t.message.clone()).unwrap_or_default();
            match filled.get(i + 1) {
                Some(next) => {
                    assert_eq!(last, format!("Tile {n} of {total} cut. Unload the mat, then load the material for tile {next}."));
                    assert_eq!(app.doc().unwrap().view.tile, *next);
                }
                None => assert_eq!(last, format!("Tile {n} of {total} cut. That's every tile: join them where they overlap.")),
            }
        }
        assert!(!app.toasts.items().iter().any(|t| t.message.starts_with("Design cut.")));
        // A shape left of the first tile can't be cut.
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.get_mut(ids[0]).unwrap().x = 0.0);
        }
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        assert!(!app.cutting());
        assert!(app.toasts.items().iter().any(|t| t.message.contains("left of the first tile")));
    }

    /// Weeding set in the Cut step is shown there with the design and cut after it.
    #[test]
    fn the_cut_step_shows_the_cuts_as_they_are_now() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_star", "design.add_circle", "mode.cut"]);
        let shown = |app: &App| {
            let (doc, mut out) = (app.doc().unwrap(), None);
            ctx.run_ui(egui::RawInput::default(), |ui| out = Some(cut_preview(ui, doc, doc.design().unwrap()))).textures_delta.clear();
            out.unwrap()
        };
        let now = |app: &App| cut::plan(&crate::design::sticker::as_cut(design(app), &app.doc().unwrap().project.layout));
        let (first, _) = shown(&app);
        assert_eq!(*first, now(&app));
        // Moved, the next frame shows it moved; undone, back where it was.
        let star = design(&app).shapes[0].id;
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.move_by(&[star], 30.0, 0.0));
        let (moved, _) = shown(&app);
        assert_ne!(*moved, *first);
        assert_eq!(*moved, now(&app));
        app.doc_mut().unwrap().undo();
        assert_eq!(*shown(&app).0, *first);
        // Over two pages, the page to cut next.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            d.pages = 2;
            for s in &mut d.shapes {
                s.print = true;
            }
        });
        let (page, at) = shown(&app);
        assert_eq!(at, (0.0, 0.0), "the first page");
        let on = crate::design::pages::on_page(design(&app), 0).unwrap();
        assert_eq!(*page, cut::plan(&crate::design::sticker::as_cut(&on, &app.doc().unwrap().project.layout)));
        assert!(!page.is_empty());
    }

    #[test]
    fn weeding_is_shown_and_cut_with_the_design() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        app.dry_run = true;
        app.settings.cut.passes = 1;
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_star", "design.add_circle", "mode.cut"]);
        let plain = cut::plan(design(&app)).len();
        if let Some(d) = app.doc_mut() {
            d.edit_design("", 0.0, |d| d.weeding = weed::Weeding { boxed: true, lines: true, ..weed::Weeding::default() });
        }
        for appearance in [craft_ui::Appearance::Light, craft_ui::Appearance::Dark, craft_ui::Appearance::HighContrast] {
            app.settings.theme.appearance = appearance;
            frame(&ctx, &mut app, &mut time);
        }
        let plan = cut::plan(design(&app));
        assert!(plan.len() > plain + 2, "{} cuts, {plain} without weeding", plan.len());
        assert!(plan.last().is_some_and(|p| p.shape == 0 && p.poly.closed), "the box last");
        let Some(Ok((_, jobs, None))) = app.design_jobs() else { panic!("no job") };
        let [stage] = jobs.as_slice() else { panic!("one stage") };
        assert_eq!(stage.job.paths.len(), plan.len());
        run(&ctx, &mut app, &mut time, &["cut.design"]);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app.cutting() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(&ctx, &mut app, &mut time);
        }
        assert!(app.toasts.items().iter().any(|t| t.message.starts_with("Design cut.")));
    }
}
