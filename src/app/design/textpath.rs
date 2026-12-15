//! Text along a path, in the inspector and the command palette: a text put on the outline of
//! another shape, where along it the text goes and on which side, and taken off again.

use egui::Ui;

use craft_ui::{Tokens, Variant};

use super::super::App;
use super::super::doc::Doc;
use super::panel::row;
use crate::design::text::{Laid, Side, Text};
use crate::design::{Design, Kind};

const COMMANDS: [&str; 2] = ["design.text_on_path", "design.text_off_path"];

/// Whether any of the shapes is text along a path.
fn on_path(design: &Design, sel: &[u64]) -> bool {
    sel.iter().any(|i| design.get(*i).is_some_and(|s| matches!(&s.kind, Kind::Text(t) if t.path.is_some())))
}

impl App {
    /// Whether one of these commands can run now; None for any other command.
    pub(in crate::app) fn text_path_command_enabled(&self, id: &str) -> Option<bool> {
        if !COMMANDS.contains(&id) {
            return None;
        }
        let doc = self.doc().filter(|d| d.project.is_design());
        let (Some(doc), Some(design)) = (doc, doc.and_then(Doc::design)) else { return Some(false) };
        let sel = doc.view.selection.as_slice();
        Some(if id == "design.text_on_path" { design.text_and_path(sel).is_some() } else { on_path(design, sel) })
    }

    /// Put the selected text on the path, or take it off. Returns false for any other command.
    pub(in crate::app) fn run_text_path(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if !COMMANDS.contains(&id) {
            return false;
        }
        let now = ctx.input(|i| i.time);
        let Some(d) = self.doc_mut() else { return true };
        let sel = d.view.selection.clone();
        if id == "design.text_off_path" {
            if d.design().is_some_and(|design| on_path(design, &sel)) {
                d.edit_design("", now, |design| design.take_text_off_path(&sel));
            }
            return true;
        }
        let Some((text, path)) = d.design().and_then(|design| design.text_and_path(&sel)) else { return true };
        let mut done = false;
        d.edit_design("", now, |design| done = design.put_text_on_path(text, path));
        // The text on its own, so its settings show.
        if done && let Some(design) = d.design() {
            d.view.selection = design.with_groups(&[text]);
        }
        true
    }
}

/// Where along its path the text goes, and on which side: in the text's settings, while
/// it's on one. Returns the undo key of a change.
pub(super) fn rows(ui: &mut Ui, laid: &Laid, new: &mut Text, t: &Tokens, pending: &mut Vec<String>) -> Option<&'static str> {
    let p = new.path.as_mut()?;
    let mut key = None;
    row(ui, "Along", t, |ui| {
        let r = ui
            .add(egui::DragValue::new(&mut p.at).range(0.0..=100.0).speed(0.2).max_decimals(1).suffix("%"))
            .on_hover_text("How far along the path the text starts, or has its middle when it's centred");
        if r.changed() {
            key = Some("design.path_at");
        }
        if ui.checkbox(&mut p.centred, "Centred").on_hover_text("The middle of the text there, rather than its start").changed() {
            key = Some("design.path");
        }
    });
    row(ui, "Side", t, |ui| {
        let mut i = Side::ALL.iter().position(|s| *s == p.side).unwrap_or(0);
        let labels: Vec<&str> = Side::ALL.iter().map(|s| s.label()).collect();
        let r =
            craft_ui::segmented(ui, &mut i, &labels).on_hover_text("The letters stand on the path, have it through their middles, or hang from it");
        if r.changed() {
            p.side = Side::ALL.get(i).copied().unwrap_or_default();
            key = Some("design.path");
        }
    });
    if ui.checkbox(&mut p.flip, "Flip to the other side").on_hover_text("The letters go the other way along the path, on its other side").changed() {
        key = Some("design.path");
    }
    if laid.too_long {
        let why = if p.closed() {
            "The text is longer than the path, so its ends run into each other."
        } else {
            "The text is longer than the path: the letters past its end carry on in a straight line."
        };
        super::super::inspector::warning(ui, why, t);
    }
    if craft_ui::button_with_icon(ui, Some("type"), "Off the path", Variant::Secondary).on_hover_text("Straight text again, where it is").clicked() {
        pending.push("design.text_off_path".into());
    }
    key
}

/// For a text selected with another shape: a button to set the text along the shape's
/// outline.
pub(super) fn put_button(ui: &mut Ui, design: &Design, sel: &[u64], pending: &mut Vec<String>) {
    if design.text_and_path(sel).is_none() {
        return;
    }
    let tip = "Sets the text along the other shape's outline. The shape stays as it is, so you can hide or delete it.";
    if craft_ui::button_with_icon(ui, Some("route"), "Put the text on the path", Variant::Secondary).on_hover_text(tip).clicked() {
        pending.push("design.text_on_path".into());
    }
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::*;
    use crate::design::Shape;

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

    fn path_of(app: &App, id: u64) -> Option<crate::design::text::TextPath> {
        match &design(app).get(id)?.kind {
            Kind::Text(t) => t.path.clone(),
            _ => None,
        }
    }

    #[test]
    fn text_goes_on_a_path_and_off_it_as_steps_to_undo() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        run(&ctx, &mut app, &mut time, &["design.add_text"]);
        let text = app.doc().unwrap().view.selection[0];
        let mut wave = 0;
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            let line = crate::design::geom::parse_svg("M40 200 C90 120 160 280 260 200").unwrap();
            wave = d.add(Shape::from_path(&line, "Wave"));
        });
        assert!(!app.command_enabled("design.text_on_path"), "the text alone");
        app.doc_mut().unwrap().view.selection = vec![text, wave];
        frame(&ctx, &mut app, &mut time);
        assert!(app.command_enabled("design.text_on_path") && !app.command_enabled("design.text_off_path"));
        let before = design(&app).clone();
        run(&ctx, &mut app, &mut time, &["design.text_on_path"]);
        let p = path_of(&app, text).expect("on the path");
        assert!(p.centred && (p.at - 50.0).abs() < 1e-9 && !p.flip, "{p:?}");
        assert_eq!(app.doc().unwrap().view.selection, vec![text], "the text, so its settings show");
        assert!(design(&app).get(wave).is_some(), "the shape stays");
        // Its settings draw, flipped and longer than the path too.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            if let Some(Shape { kind: Kind::Text(t), .. }) = d.get_mut(text) {
                t.text = "A great many words, more than the wave is long".into();
                if let Some(p) = &mut t.path {
                    p.flip = true;
                }
            }
        });
        frame(&ctx, &mut app, &mut time);
        assert!(app.command_enabled("design.text_off_path"));
        run(&ctx, &mut app, &mut time, &["design.text_off_path"]);
        assert!(path_of(&app, text).is_none());
        run(&ctx, &mut app, &mut time, &["edit.undo", "edit.undo", "edit.undo"]);
        assert_eq!(*design(&app), before);
    }
}
