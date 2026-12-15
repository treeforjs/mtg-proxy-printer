//! "Scan a drawing…": a box to scan a drawing on the printer's scanner (or open a scan made
//! another way), showing what's traced from it in pink over the scan as the settings change,
//! and adding it to the design at its true size, as one step to undo.

use std::path::PathBuf;
use std::sync::Arc;

use egui::{Color32, Id, Pos2, Rect, Sense, Stroke, Ui, vec2};

use craft_ui::tokens::space;
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::super::App;
use super::super::commands::Mode;
use super::super::dialogs::{modal_frame, title};
use super::super::inspector::warning;
use super::super::jobs::{DialogPurpose, Msg};
use super::panel::{note, row};
use super::picture::percent;
use crate::design::geom::{self, Poly};
use crate::design::scan::{self, RESOLUTIONS, Scanned, Settings};
use crate::scanner::{self, Scanner};

const COMMAND: &str = "design.scan_drawing";

/// What the scan's shapes are called.
const NAME: &str = "Scanned drawing";

/// The colour the trace is shown in over the scan: the trace preview's pink.
const PREVIEW: Color32 = Color32::from_rgb(0xE0, 0x3E, 0x8C);

/// The box, while it's open.
#[derive(Clone, Default)]
struct Open {
    /// The design the drawing goes in.
    doc: u64,
    scanners: Option<Result<Vec<Scanner>, String>>,
    scanner: usize,
    /// The scan, once there is one, cropped to the drawing.
    scanned: Option<Arc<Scanned>>,
    texture: Option<egui::TextureHandle>,
    /// What tracing found, and the settings it was found with.
    traced: Option<([u64; 4], Arc<Found>)>,
}

/// What tracing the scan finds, flattened to draw over it.
struct Found {
    polys: Vec<Poly>,
    outlines: usize,
    holes: usize,
}

fn open_id() -> Id {
    Id::new("design_scan_open")
}

/// Where the settings are kept between scans (and between runs of the app).
fn settings_id() -> Id {
    Id::new("design_scan_settings")
}

fn settings(ctx: &egui::Context) -> Settings {
    ctx.data_mut(|d| d.get_persisted(settings_id())).unwrap_or_default()
}

fn get(ctx: &egui::Context) -> Option<Open> {
    ctx.data(|d| d.get_temp::<Open>(open_id()))
}

fn put(ctx: &egui::Context, open: Open) {
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

fn close(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_temp::<Open>(open_id()));
}

/// "84 × 60 mm" in the design's units.
fn size_text(scanned: &Scanned, inches: bool) -> String {
    let (w, h) = scanned.size_mm();
    format!("{} × {}", crate::design::length_text(w, inches), crate::design::length_text(h, inches))
}

/// The trace for these settings: worked out again only when they've changed.
fn found(open: &mut Open, s: &Settings) -> Option<Arc<Found>> {
    let scanned = open.scanned.as_ref()?;
    let key = s.trace_key();
    if let Some((k, f)) = &open.traced
        && *k == key
    {
        return Some(f.clone());
    }
    let traced = scanned.trace(s);
    let f = Arc::new(Found { polys: geom::flatten(&traced.d, 0.1), outlines: traced.outlines, holes: traced.holes });
    open.traced = Some((key, f.clone()));
    Some(f)
}

/// The scan, as big as fits in `max`, with the trace over it in pink.
fn preview(ui: &mut Ui, open: &mut Open, found: Option<&Found>, max: egui::Vec2, t: &Tokens) {
    let Some(scanned) = open.scanned.clone() else { return };
    let (pw, ph) = scanned.work.dimensions();
    let tex = open.texture.get_or_insert_with(|| {
        let image = egui::ColorImage::from_rgb([pw as usize, ph as usize], scanned.work.as_raw());
        ui.ctx().load_texture("design-scan", image, egui::TextureOptions::LINEAR)
    });
    let f = (max.x / pw.max(1) as f32).min(max.y / ph.max(1) as f32);
    let size = vec2(pw as f32 * f, ph as f32 * f);
    ui.vertical_centered(|ui| {
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let painter = ui.painter_at(r);
        painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        painter.rect_stroke(r, 0.0, Stroke::new(1.0, t.border), egui::StrokeKind::Outside);
        let (w_mm, h_mm) = scanned.size_mm();
        let at = |(x, y): geom::Point| r.center() + vec2((x / w_mm) as f32 * r.width(), (y / h_mm) as f32 * r.height());
        for p in found.map(|f| f.polys.as_slice()).unwrap_or_default() {
            let pts: Vec<Pos2> = p.pts.iter().map(|&q| at(q)).collect();
            painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(2.5, Color32::from_white_alpha(200))));
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.2, PREVIEW)));
        }
    });
}

impl App {
    /// "Scan a drawing…" opens the box, in a new design when a card project is open. False
    /// for any other command.
    pub(in crate::app) fn run_scan(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if id != COMMAND {
            return false;
        }
        self.open_scan_drawing(ctx);
        true
    }

    pub(in crate::app) fn open_scan_drawing(&mut self, ctx: &egui::Context) {
        if !self.designing() {
            self.new_design();
        }
        self.home = false;
        self.mode = Mode::Cards;
        let Some(doc) = self.doc().map(|d| d.id) else { return };
        put(ctx, Open { doc, ..Open::default() });
        self.look_for_drawing_scanners(ctx);
    }

    fn look_for_drawing_scanners(&mut self, ctx: &egui::Context) {
        if let Some(mut open) = get(ctx) {
            open.scanners = None;
            put(ctx, open);
        }
        self.jobs.spawn(ctx, "Looking for scanners", false, |r| {
            r.send(Msg::Scanners(scanner::list()));
            Ok(())
        });
    }

    /// The scanners found, for the box if it's open.
    pub(in crate::app) fn drawing_scanners_found(&mut self, ctx: &egui::Context, found: &Result<Vec<Scanner>, String>) {
        let Some(mut open) = get(ctx) else { return };
        open.scanner = super::super::measure::preferred(found.as_deref().unwrap_or_default());
        open.scanners = Some(found.clone());
        put(ctx, open);
    }

    /// Scan the glass with the scanner chosen, at the resolution chosen.
    fn scan_drawing(&mut self, ctx: &egui::Context, device: String, dpi: u32) {
        let Some(dir) = crate::paths::data_dir().map(|d| d.join("scans")) else {
            return self.toasts.push(Toast::error("Couldn't find a folder for scans: HOME isn't set."));
        };
        let path = dir.join(format!("drawing-{}.png", crate::colorcal::now()));
        self.jobs.spawn(ctx, "Scanning", false, move |r| {
            r.progress("Scanning the drawing", None);
            std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make a folder for scans: {e}"))?;
            scanner::scan_drawing(&device, &path, dpi)?;
            r.progress("Finding the drawing on the scan", None);
            r.send(Msg::DrawingScanned(Box::new(scan::read(&path, dpi)?)));
            Ok(())
        });
    }

    /// Read a scan made another way, `dpi` to the inch unless its file says.
    pub(in crate::app) fn read_drawing_scan(&mut self, ctx: &egui::Context, path: PathBuf, dpi: u32) {
        self.jobs.spawn(ctx, "Reading the scan", false, move |r| {
            r.progress("Finding the drawing on the scan", None);
            r.send(Msg::DrawingScanned(Box::new(scan::read(&path, dpi)?)));
            Ok(())
        });
    }

    /// A scan chosen in the file dialog.
    pub(in crate::app) fn drawing_scan_chosen(&mut self, ctx: &egui::Context, path: PathBuf) {
        let dpi = settings(ctx).dpi;
        self.read_drawing_scan(ctx, path, dpi);
    }

    /// A scan made and cropped to the drawing: shown in the box, if it's still open.
    pub(in crate::app) fn drawing_scanned(&mut self, ctx: &egui::Context, scanned: Scanned) {
        let Some(mut open) = get(ctx) else { return };
        open.scanned = Some(Arc::new(scanned));
        open.texture = None;
        open.traced = None;
        put(ctx, open);
    }

    /// Add the scan's shapes to the design, as the box has them set, and close it.
    fn add_scanned(&mut self, ctx: &egui::Context, open: &Open, s: &Settings) {
        let now = ctx.input(|i| i.time);
        let Some(scanned) = &open.scanned else { return };
        let shapes = match scanned.shapes(s, NAME) {
            Ok(shapes) => shapes,
            Err(e) => return self.toasts.push(Toast::info(e)),
        };
        let Some(d) = self.doc_by_id(open.doc).filter(|d| d.project.is_design()) else { return };
        let mut ids = Vec::new();
        d.edit_design("", now, |design| ids = design.add_scan(shapes));
        if let Some(design) = d.design() {
            d.view.selection = design.with_groups(&ids);
        }
        close(ctx);
        let what = if s.picture { "with the scan to print, and its cut outline" } else { "as a cut outline" };
        self.toasts.push(Toast::undo(format!("Added the drawing at its true size, {what}")));
    }

    /// The box, while it's open: the scanner, the resolution, the scan with what's traced
    /// from it, the settings, and the button to add it.
    pub(in crate::app) fn scan_drawing_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut open) = get(ctx) else { return };
        let Some(inches) = self.doc_by_id(open.doc).and_then(|d| d.design().map(|d| d.inches)) else {
            close(ctx);
            return;
        };
        let mut s = settings(ctx);
        let before = s;
        let (scanning, reading) = (self.jobs.is_running("Scanning"), self.jobs.is_running("Reading the scan"));
        let found = found(&mut open, &s);
        let (mut scan, mut look, mut choose, mut add, mut cancel) = (false, false, false, false, false);
        let r = egui::Modal::new(Id::new("design-scan")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(560.0);
            title(ui, "Scan a drawing", t);
            note(
                ui,
                "Draw in dark ink on white paper. Lay it face down on the glass and close the lid. It's traced at its true size, so a circle drawn 3 cm across cuts 3 cm across.",
                t,
            );
            ui.add_space(space::SM);
            row(ui, "Scanner", t, |ui| match &open.scanners {
                None => note(ui, "Looking for scanners\u{2026}", t),
                Some(Err(e)) => {
                    warning(ui, e, t);
                    look |= craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked();
                }
                Some(Ok(list)) if list.is_empty() => {
                    note(ui, "None found. You can open a scan made another way.", t);
                    look |= craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked();
                }
                Some(Ok(list)) => {
                    let current = list.get(open.scanner).map_or("", |s| s.label.as_str()).to_owned();
                    egui::ComboBox::from_id_salt("drawing-scanner").selected_text(current).width(340.0).show_ui(ui, |ui| {
                        for (i, sc) in list.iter().enumerate() {
                            ui.selectable_value(&mut open.scanner, i, &sc.label);
                        }
                    });
                    look |= craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked();
                }
            });
            row(ui, "Resolution", t, |ui| {
                let mut i = RESOLUTIONS.iter().position(|r| *r == s.dpi).unwrap_or(1);
                let labels: Vec<String> = RESOLUTIONS.iter().map(|r| format!("{r} dpi")).collect();
                let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
                if craft_ui::segmented(ui, &mut i, &labels)
                    .on_hover_text("Pixels to the inch: more follows fine lines more closely, and takes longer")
                    .changed()
                {
                    s.dpi = RESOLUTIONS.get(i).copied().unwrap_or(300);
                }
            });
            let has_scanner = open.scanners.as_ref().and_then(|s| s.as_ref().ok()).is_some_and(|l| !l.is_empty());
            ui.horizontal(|ui| {
                ui.add_enabled_ui(has_scanner && !scanning && !reading, |ui| {
                    let label = if scanning { "Scanning\u{2026}" } else if open.scanned.is_some() { "Scan again" } else { "Scan" };
                    let variant = if open.scanned.is_some() { Variant::Secondary } else { Variant::Primary };
                    scan |= craft_ui::button_with_icon(ui, Some("scan"), label, variant).clicked();
                });
                ui.add_enabled_ui(!scanning && !reading, |ui| {
                    choose |= craft_ui::button_with_icon(ui, Some("folder-open"), "Open a scan\u{2026}", Variant::Ghost)
                        .on_hover_text("A PNG or JPG scanned another way: its size comes from its pixels to the inch")
                        .clicked();
                });
            });
            if let Some(scanned) = open.scanned.clone() {
                ui.add_space(space::SM);
                preview(ui, &mut open, found.as_deref(), vec2(528.0, 300.0), t);
                ui.add_space(space::XS);
                let what = match found.as_deref().map_or((0, 0), |f| (f.outlines, f.holes)) {
                    (0, _) => "nothing traced with these settings".to_owned(),
                    (1, _) => "1 outline, shown in pink".to_owned(),
                    (n, 0) => format!("{n} outlines, shown in pink"),
                    (n, 1) => format!("{n} outlines, 1 of them a hole, shown in pink"),
                    (n, h) => format!("{n} outlines, {h} of them holes, shown in pink"),
                };
                note(ui, &format!("{}, scanned at {:.0} to the inch: {what}.", size_text(&scanned, inches), scanned.dpi), t);
                ui.add_space(space::XS);
                row(ui, "Darker than", t, |ui| percent(ui, &mut s.threshold, "Parts darker than this, against the paper, are traced round"));
                row(ui, "Cut round", t, |ui| {
                    let mut i = usize::from(s.outside);
                    if craft_ui::segmented(ui, &mut i, &["Every part", "The outside"]).changed() {
                        s.outside = i == 1;
                    }
                });
                row(ui, "Specks", t, |ui| {
                    ui.add(egui::Slider::new(&mut s.specks, 0.0..=5.0).suffix(" mm").max_decimals(1))
                        .on_hover_text("Specks of dust smaller across than this are left out, and holes as small filled in");
                });
                row(ui, "Smoothing", t, |ui| {
                    percent(ui, &mut s.smoothing, "More rounds the outline into smooth curves, keeping only its sharpest corners")
                });
                ui.checkbox(&mut s.picture, "Keep the scan as a picture, to print and cut round")
                    .on_hover_text("The scan prints, and the outline is cut round it where it printed");
            }
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(found.as_ref().is_some_and(|f| f.outlines > 0), |ui| {
                    add |= craft_ui::button(ui, "Add to the design", Variant::Primary).clicked();
                });
                cancel |= craft_ui::button(ui, "Cancel", Variant::Secondary).clicked();
            });
        });
        if s != before {
            ctx.data_mut(|d| d.insert_persisted(settings_id(), s));
        }
        let device = open.scanners.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.get(open.scanner)).map(|sc| sc.device.clone());
        if cancel || r.should_close() {
            close(ctx);
            return;
        }
        if add {
            return self.add_scanned(ctx, &open, &s);
        }
        put(ctx, open);
        if look {
            self.look_for_drawing_scanners(ctx);
        }
        if scan && let Some(device) = device {
            self.scan_drawing(ctx, device, s.dpi);
        }
        if choose {
            self.jobs.dialog(ctx, DialogPurpose::OpenDrawingScan, || {
                rfd::FileDialog::new()
                    .set_title("Open a scan of a drawing")
                    .add_filter("PNG and JPG pictures", &crate::design::picture::EXTENSIONS)
                    .pick_file()
                    .into_iter()
                    .collect()
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::App;
    use super::*;
    use crate::design::{Design, Kind};
    use egui::Vec2;

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 900.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
    }

    fn design(app: &App) -> &Design {
        app.doc().and_then(super::super::super::doc::Doc::design).unwrap()
    }

    /// A drawing as the scanner would send it: a ring 30 mm across on paper, at 300 dpi.
    fn scanned() -> Scanned {
        let per_mm = 300.0 / crate::design::MM_PER_INCH;
        let img = image::RgbImage::from_fn(600, 500, |x, y| {
            let d = (f64::from(x) / per_mm - 25.0).hypot(f64::from(y) / per_mm - 20.0);
            image::Rgb(if (10.0..=15.0).contains(&d) { [20, 20, 30] } else { [240, 238, 235] })
        });
        scan::from_image(img, 300.0).unwrap()
    }

    #[test]
    fn a_scanned_drawing_comes_into_a_design_at_its_true_size() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        assert!(app.command_enabled(COMMAND), "scanning starts a design");
        app.pending.push(COMMAND.into());
        frame(&ctx, &mut app, &mut time);
        assert!(app.designing() && get(&ctx).is_some(), "a new design, with the box open");
        // The scan arrives (no scanner here), and shows with its trace.
        app.drawing_scanned(&ctx, scanned());
        frame(&ctx, &mut app, &mut time);
        let open = get(&ctx).unwrap();
        assert!(open.texture.is_some());
        assert_eq!(open.traced.as_ref().map(|(_, f)| (f.outlines, f.holes)), Some((2, 1)));
        let unnamed = crate::app::access::tests::unnamed_after(&ctx, &mut app, &[]);
        assert!(unnamed.is_empty(), "a screen reader can read the box: {unnamed:#?}");
        // Added: one outline, 30 mm across, in the middle of the material.
        app.add_scanned(&ctx, &open, &Settings::default());
        assert!(get(&ctx).is_none(), "the box closes");
        let d = design(&app);
        assert_eq!(d.shapes.len(), 1);
        assert!(matches!(d.shapes[0].kind, Kind::Path { .. }) && d.shapes[0].name == NAME);
        let b = d.shapes[0].bounds().unwrap();
        assert!((b.w() - 30.0).abs() < 0.4 && (b.h() - 30.0).abs() < 0.4, "{b:?}");
        assert!((b.center().0 - d.material.w / 2.0).abs() < 0.1);
        assert_eq!(app.doc().unwrap().view.selection, vec![d.shapes[0].id]);
        // Again, kept as a picture to print, with the outline behind it.
        for c in ["edit.undo", COMMAND] {
            app.pending.push(c.into());
            frame(&ctx, &mut app, &mut time);
        }
        assert!(design(&app).shapes.is_empty());
        app.drawing_scanned(&ctx, scanned());
        let open = get(&ctx).unwrap();
        app.add_scanned(&ctx, &open, &Settings { picture: true, ..Settings::default() });
        let d = design(&app);
        assert_eq!(d.shapes.len(), 2);
        assert!(matches!(d.shapes[1].kind, Kind::Image(_)) && d.shapes[0].group == d.shapes[1].group);
        assert_eq!(app.doc().unwrap().view.selection.len(), 2);
        frame(&ctx, &mut app, &mut time);
    }
}
