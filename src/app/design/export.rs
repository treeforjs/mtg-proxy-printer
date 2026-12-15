//! Exporting a design: a dialog to choose the kind of file and what goes in it, then where
//! to save it.

use std::path::PathBuf;

use egui::Id;

use craft_ui::tokens::space;
use craft_ui::{Tokens, Variant};

use super::super::App;
use super::super::dialogs::{modal_frame, title};
use super::super::doc::Doc;
use super::super::jobs::{DialogPurpose, Msg};
use super::panel::{note, row};
use crate::design::export::{self, DPI_RANGE, Export, Format};

const JOB: &str = "Exporting";

/// Where the choices are kept between exports (and between runs of the app).
fn settings_id() -> Id {
    Id::new("design_export_settings")
}

fn open_id() -> Id {
    Id::new("design_export_open")
}

fn settings(ctx: &egui::Context) -> Export {
    ctx.data_mut(|d| d.get_persisted(settings_id())).unwrap_or_default()
}

fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false)
}

fn set_open(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

impl App {
    /// "Export the design…" opens the export dialog. False for any other command.
    pub(in crate::app) fn run_export(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if id != "file.export_design" {
            return false;
        }
        set_open(ctx, true);
        true
    }

    /// The export dialog, while it's open: what to export, as what, and a button to choose
    /// the file.
    pub(in crate::app) fn export_design_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        if !is_open(ctx) {
            return;
        }
        let Some((doc, name, design, any_selected)) =
            self.doc().filter(|d| d.project.is_design()).and_then(|d| Some((d.id, d.title(), d.design()?.clone(), !d.view.selection.is_empty())))
        else {
            set_open(ctx, false);
            return;
        };
        let mut how = settings(ctx);
        let before = how;
        let mut go = false;
        let r = egui::Modal::new(Id::new("export-design")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(480.0);
            title(ui, "Export the design", t);
            row(ui, "What", t, |ui| {
                ui.add_enabled_ui(any_selected, |ui| {
                    let mut i = usize::from(how.selection && any_selected);
                    if craft_ui::segmented(ui, &mut i, &["The whole design", "The selection"]).on_disabled_hover_text("Nothing is selected").changed()
                    {
                        how.selection = i == 1;
                    }
                });
            });
            row(ui, "Format", t, |ui| {
                let mut i = Format::ALL.iter().position(|f| *f == how.format).unwrap_or(0);
                let labels: Vec<&str> = Format::ALL.iter().map(|f| f.label()).collect();
                if craft_ui::segmented(ui, &mut i, &labels).changed() {
                    how.format = Format::ALL.get(i).copied().unwrap_or_default();
                }
            });
            note(ui, how.format.about(), t);
            if how.format == Format::Png {
                ui.add_space(space::XS);
                row(ui, "Detail", t, |ui| {
                    ui.add(egui::DragValue::new(&mut how.dpi).range(DPI_RANGE).speed(2.0).suffix(" dpi"))
                        .on_hover_text("Pixels to the inch: 300 is enough to print, 150 to look at on a screen");
                });
                let (w, h) = export::png_size(&design, how.dpi);
                note(ui, &format!("{w} × {h} pixels, the size of the material."), t);
            }
            ui.add_space(space::MD);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if craft_ui::button_with_icon(ui, Some("file-output"), "Export\u{2026}", Variant::Primary).clicked() {
                        go = true;
                    }
                    if craft_ui::button(ui, "Cancel", Variant::Secondary).clicked() {
                        set_open(ctx, false);
                    }
                });
            });
        });
        if r.should_close() {
            set_open(ctx, false);
        }
        if how != before {
            ctx.data_mut(|d| d.insert_persisted(settings_id(), how));
        }
        if go {
            set_open(ctx, false);
            let how = Export { selection: how.selection && any_selected, ..how };
            let file = format!("{name}.{}", how.format.extension());
            let (label, ext) = (how.format.label(), how.format.extension());
            self.jobs.dialog(ctx, DialogPurpose::ExportDesign { doc, how }, move || {
                rfd::FileDialog::new().set_title("Export the design").set_file_name(file).add_filter(label, &[ext]).save_file().into_iter().collect()
            });
        }
    }

    /// Export the design to `path`, in the background.
    pub(in crate::app) fn export_design_to(&mut self, ctx: &egui::Context, doc: u64, path: PathBuf, how: Export) {
        let Some(d) = self.docs.iter().find(|d| d.id == doc) else { return };
        let Some(design) = d.design().cloned() else { return };
        let only = how.selection.then(|| d.view.selection.clone());
        self.jobs.spawn(ctx, JOB, false, move |r| {
            r.progress("Drawing the design", None);
            let path = export::write(&design, only.as_deref(), &path, how.format, how.dpi)?;
            r.send(Msg::Saved { message: format!("Exported the design to {}.", super::super::file_name(&path)) });
            Ok(())
        });
    }
}

/// Whether there's anything to export: a design with a shape shown.
pub(super) fn can_export(doc: Option<&Doc>) -> bool {
    doc.and_then(Doc::design).is_some_and(|d| d.shapes.iter().any(|s| !s.hidden))
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, Rect, vec2};

    use super::*;
    use crate::design::Design;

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

    #[test]
    fn the_dialog_opens_only_for_a_design_and_the_file_is_written_in_the_background() {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Vec::new());
        let mut time = 0.0;
        assert!(!app.command_enabled("file.export_design"), "no design");
        run(&ctx, &mut app, &mut time, &["file.new_design"]);
        assert!(!app.command_enabled("file.export_design"), "nothing in it");
        run(&ctx, &mut app, &mut time, &["design.add_heart", "design.add_star"]);
        assert!(app.command_enabled("file.export_design"));
        run(&ctx, &mut app, &mut time, &["file.export_design"]);
        assert!(is_open(&ctx));
        // Each format's choices are drawn.
        for format in Format::ALL {
            ctx.data_mut(|d| d.insert_persisted(settings_id(), Export { format, selection: true, ..Export::default() }));
            frame(&ctx, &mut app, &mut time);
            assert!(is_open(&ctx));
        }
        let dir = std::env::temp_dir().join(format!("design-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = app.doc().unwrap().id;
        // Only the star, which was added last and so is selected.
        let how = Export { format: Format::Svg, selection: true, dpi: 100 };
        app.export_design_to(&ctx, doc, dir.join("star"), how);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while app.jobs.is_running(JOB) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
            frame(&ctx, &mut app, &mut time);
        }
        frame(&ctx, &mut app, &mut time);
        let svg = std::fs::read_to_string(dir.join("star.svg")).unwrap();
        assert_eq!(svg.matches("<path").count(), 1);
        let back = crate::design::import::svg(svg.as_bytes(), "star").unwrap();
        let design: &Design = app.doc().and_then(Doc::design).unwrap();
        assert_eq!(back.first().map(|s| s.name.as_str()), design.shapes.get(1).map(|s| s.name.as_str()));
        let _ = std::fs::remove_dir_all(dir);
    }
}
