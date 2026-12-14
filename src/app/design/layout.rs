//! Laying a design out on the material: nesting shapes close together to save it.

use egui::Ui;

use craft_ui::tokens::space;
use craft_ui::{Toast, Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::super::jobs::Msg;
use super::panel::{length, note, row};
use crate::design::nest::{self, Report, Turns};
use crate::design::{Design, MM_PER_INCH};

/// The background job that nests a design.
pub const NEST_JOB: &str = "Nesting";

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
pub fn nest_section(ui: &mut Ui, doc: &mut Doc, design: &Design, nesting: bool, now: f64, t: &Tokens, pending: &mut Vec<String>) {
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
        if let Some(u) = nest::used(design) {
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
}
