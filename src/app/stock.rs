//! Keeping count of materials and papers: the Stock section of the Cut panel, the paper's
//! stock in the Print panel, what's running low on Home, and taking off what each real cut
//! or print used once it's done.

use egui::{RichText, Ui};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::App;
use super::inspector::{note, row, warning};
use crate::cutter::gpgl::Mat;
use crate::design::mats;
use crate::stock::{self, Left, Stock, Take};

/// A job under way that takes from stock once it's done.
pub struct Tracked {
    pub job: u64,
    pub takes: Vec<Take>,
}

/// The rows to keep count of a stock: how much is left, as sheets or (when `rolls`) a roll,
/// when it's running low, and adding what you bought. True when it changed.
/// Running low is warned of here unless `low_shown` elsewhere.
fn stock_rows(ui: &mut Ui, salt: &str, stock: &mut Option<Stock>, rolls: bool, low_shown: bool, t: &Tokens) -> bool {
    let mut changed = false;
    let Some(s) = stock else {
        row(ui, "In stock", t, |ui| {
            if craft_ui::button(ui, "Keep count", Variant::Secondary)
                .on_hover_text("Count how much you have: each cut or print takes off what it uses, and the app says when you're running low")
                .clicked()
            {
                *stock = Some(Stock::sheets("", 0));
                changed = true;
            }
        });
        return changed;
    };
    let mut forget = false;
    if rolls {
        row(ui, "Comes as", t, |ui| {
            let mut i = usize::from(s.is_roll());
            if craft_ui::segmented(ui, &mut i, &["Sheets", "A roll"]).changed() {
                s.left = if i == 1 { Left::Roll { length: 0.0, width: mats::ROLL_SIZES[0].1 } } else { Left::Sheets(0) };
                s.low = None;
                changed = true;
            }
        });
    }
    let roll = s.is_roll();
    row(ui, if roll { "Left" } else { "Sheets left" }, t, |ui| {
        changed |= match &mut s.left {
            Left::Sheets(n) => ui.add(egui::DragValue::new(n).range(0..=100_000).speed(0.2)).changed(),
            Left::Roll { length, .. } => {
                ui.add(egui::DragValue::new(length).range(0.0..=1_000_000.0).speed(5.0).max_decimals(0).suffix(" mm")).changed()
            }
        };
        changed |= bought_more(ui, salt, s);
        forget = craft_ui::icon_button(ui, "x", &Tip::new("Stop counting it"), false).clicked();
    });
    if let Left::Roll { width, .. } = &mut s.left {
        changed |=
            row(ui, "Roll width", t, |ui| ui.add(egui::DragValue::new(width).range(0.0..=2000.0).speed(1.0).max_decimals(1).suffix(" mm"))).changed();
    }
    let mut low = s.low_at();
    let unit = if roll { " mm" } else { " sheets" };
    if row(ui, "Low at", t, |ui| {
        ui.add(egui::DragValue::new(&mut low).range(0.0..=100_000.0).speed(if roll { 5.0 } else { 0.2 }).max_decimals(0).suffix(unit))
    })
    .on_hover_text("Running low at this much or less: it's said on Home and here")
    .changed()
    {
        s.low = Some(low);
        changed = true;
    }
    if s.amount() <= 0.0 {
        warning(ui, &format!("There's {} left.", s.text()), t);
    } else if s.is_low() && !low_shown {
        warning(ui, &format!("Running low: {} left.", s.text()), t);
    } else {
        note(ui, &format!("{} left.", capitalised(&s.text())), t);
    }
    if forget {
        *stock = None;
        changed = true;
    }
    changed
}

/// "I bought more", and how much: added to what's left. True when it was.
fn bought_more(ui: &mut Ui, salt: &str, s: &mut Stock) -> bool {
    let id = egui::Id::new(("bought_more", salt));
    let button = craft_ui::button(ui, "I bought more", Variant::Ghost).on_hover_text("Add what you bought to what's left");
    let mut added = false;
    egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        let roll = s.is_roll();
        let mut amount: f64 = ui.data_mut(|d| *d.get_temp_mut_or(id, if roll { mats::ROLL_SIZES[1].2 } else { 10.0 }));
        ui.horizontal(|ui| {
            let drag = if roll {
                egui::DragValue::new(&mut amount).range(0.0..=100_000.0).speed(5.0).max_decimals(0).suffix(" mm")
            } else {
                egui::DragValue::new(&mut amount).range(0.0..=10_000.0).speed(0.2).max_decimals(0).suffix(" sheets")
            };
            super::access::name(&ui.add(drag), "How much you bought");
            if craft_ui::button(ui, "Add", Variant::Primary).clicked() {
                s.add(amount);
                added = true;
                ui.close();
            }
        });
        if roll {
            ui.horizontal(|ui| {
                for (name, _, length) in mats::ROLL_SIZES {
                    if ui.small_button(name).on_hover_text("A roll this long").clicked() {
                        amount = length;
                    }
                }
            });
        }
        ui.data_mut(|d| d.insert_temp(id, amount));
    });
    added
}

fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The paper's stock, in the Print panel: sheets only, and what printing `sheets` of them
/// would be short of. True when it changed.
pub(super) fn paper_rows(ui: &mut Ui, paper: &mut crate::printing::Paper, sheets: Option<u32>, t: &Tokens) -> bool {
    let changed = stock_rows(ui, &format!("paper {}", paper.name), &mut paper.stock, false, false, t);
    if let (Some(s), Some(n)) = (&paper.stock, sheets)
        && f64::from(n) > s.amount()
    {
        warning(ui, &format!("Printing these takes {}: more than there is.", s.amount_text(f64::from(n))), t);
    }
    changed
}

impl App {
    /// Take what job `job` used off the stock, now that it's done. A job that failed or was
    /// stopped takes nothing.
    pub(super) fn job_ended(&mut self, job: u64, finished: bool, now: f64) {
        let Some(i) = self.tracked.iter().position(|t| t.job == job) else { return };
        let tracked = self.tracked.remove(i);
        if !finished || tracked.takes.is_empty() {
            return;
        }
        for said in stock::take_off(&mut self.settings, &tracked.takes) {
            self.toasts.push(Toast::info(said));
        }
        self.settings_touched(now);
    }

    /// Remember what a job takes from stock, to take it off when it's done; and say first if
    /// there isn't enough of something it needs, `needs` being all the job still needs.
    pub(super) fn track(&mut self, job: u64, takes: Vec<Take>, needs: &[Take]) {
        for short in stock::short(&self.settings, needs) {
            self.toasts.push(Toast::info(short));
        }
        if !takes.is_empty() {
            self.tracked.push(Tracked { job, takes });
        }
    }

    /// What cutting the design's next mat, tile or the whole of it takes from stock: a sheet
    /// of its material, or the length of roll it uses. Printed designs were taken off the
    /// paper as they printed. `mat` is the mat being cut, when there are several; `tile` when
    /// it's cut in tiles.
    pub(super) fn design_cut_takes(&self, mat: Option<(usize, &crate::design::Design)>, tile: bool) -> Vec<Take> {
        let Some(d) = self.doc() else { return Vec::new() };
        let Some(design) = d.design() else { return Vec::new() };
        if crate::design::print::prints(design) {
            return Vec::new();
        }
        let (material, on) = match mat {
            Some((k, on)) => (mats::mat_material(design, &d.mat_plans(), k), on),
            None => (design.cut_material.clone(), design),
        };
        let Some(id) = material else { return Vec::new() };
        let take = match (design.mat == Mat::None, tile) {
            (true, false) => Take::roll(&id, mats::roll_used(on)),
            (true, true) => Take::roll(&id, design.material.h),
            (false, _) => Take::mat(&id, design.material.h),
        };
        vec![take]
    }

    /// All the design in front of you still takes from stock to cut: the mats not cut yet, the
    /// tiles from the one to cut next, or the whole of it.
    pub(super) fn design_cut_needs(&self) -> Vec<Take> {
        let Some(d) = self.doc() else { return Vec::new() };
        let Some(design) = d.design() else { return Vec::new() };
        if crate::design::print::prints(design) {
            return Vec::new();
        }
        if design.tiling.on {
            let tiles = crate::design::tile::layout(design).filled().into_iter().filter(|n| *n >= d.view.tile).count();
            return (0..tiles).flat_map(|_| self.design_cut_takes(None, true)).collect();
        }
        if mats::split(design) {
            let plans = d.mat_plans();
            return (0..plans.len())
                .filter(|&k| !d.mat_is_cut(design, &plans, k))
                .filter_map(|k| mats::on_mat(design, &plans, k).map(|on| (k, on)))
                .flat_map(|(k, on)| self.design_cut_takes(Some((k, &on)), false))
                .collect();
        }
        self.design_cut_takes(None, false)
    }

    /// The Stock section of the Cut panel: how much there is of the material chosen, and
    /// whether that's enough for the job.
    pub(super) fn stock_section(&mut self, ui: &mut Ui, t: &Tokens) {
        let Some(id) = self.settings.cut_material.clone() else { return };
        let Some(m) = crate::materials::find(&self.settings.materials, &id) else { return };
        let mut s = stock::of_material(&self.settings.stock, &id).cloned();
        let designing = self.designing();
        let printed = !designing || self.design_prints();
        let needs = if printed { Vec::new() } else { self.design_cut_needs() };
        let mut changed = false;
        craft_ui::section(ui, "stock", "Stock", s.is_some(), |ui| {
            // Running low is said under the material's name, above.
            changed = stock_rows(ui, &format!("material {id}"), &mut s, true, true, t);
            match (&s, printed) {
                (_, true) => {
                    let what = if designing { "This design prints" } else { "Cards print" };
                    note(
                        ui,
                        &format!(
                            "{what} on the paper in the printer: its sheets are counted in the Print panel, and cutting them takes nothing more."
                        ),
                        t,
                    );
                }
                (Some(s), false) => {
                    let need: f64 =
                        stock::combine(&needs).iter().filter(|n| n.from == stock::Source::Material(id.clone())).map(|n| s.used_by(n)).sum();
                    if need > 0.0 {
                        let what = format!("Cutting it takes {}", s.amount_text(need));
                        let roll = if s.is_roll() && self.doc().and_then(|d| d.design()).is_some_and(|d| d.mat == Mat::None) {
                            format!(", with {:.0} mm at each end to feed in and cut off", stock::ROLL_LEAD_MM)
                        } else {
                            String::new()
                        };
                        if need > s.amount() + 1e-6 {
                            warning(ui, &format!("{what}{roll}: more than there is of the {}.", m.name.to_lowercase()), t);
                        } else {
                            note(ui, &format!("{what}{roll}."), t);
                        }
                    }
                }
                (None, false) => {}
            }
        });
        if changed {
            stock::set_material(&mut self.settings.stock, &id, s);
            let now = ui.input(|i| i.time);
            self.settings_touched(now);
        }
    }

    /// The stocks running low, on Home, when any are.
    pub(super) fn running_low(&mut self, ui: &mut Ui, t: &Tokens) {
        let low = stock::running_low(&self.settings);
        if low.is_empty() {
            return;
        }
        ui.label(RichText::new("Running low").font(craft_ui::fonts::semibold(ui.ctx(), type_size::TITLE)).color(t.text));
        ui.add_space(space::SM);
        egui::Frame::new()
            .fill(t.surface)
            .stroke(egui::Stroke::new(1.0, t.border))
            .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::LG))
            .inner_margin(egui::Margin::same(space::MD as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (name, left) in &low {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        craft_ui::icons::paint(ui, r, "package", t.warning);
                        ui.label(RichText::new(name).size(type_size::BODY).color(t.text));
                        ui.label(RichText::new(format!("{left} left")).size(type_size::SMALL).color(t.text_muted));
                    });
                }
                ui.add_space(space::XS);
                note(ui, "Add what you buy with I bought more: a material's under Stock in the Cut panel, a paper's in the Print panel.", t);
            });
        ui.add_space(space::XL);
    }
}

/// What's left of material `id`, when it's running low, for beside its name.
pub(super) fn low_text(own: &[Stock], id: &str) -> Option<String> {
    stock::of_material(own, id).filter(|s| s.is_low()).map(|s| format!("{} left", s.text()))
}

#[cfg(test)]
mod tests {
    use super::super::App;
    use super::super::commands::Mode;
    use crate::stock::{Left, Stock};
    use egui::{Pos2, Rect, vec2};

    fn frame(ctx: &egui::Context, app: &mut App, time: &mut f64) {
        *time += 0.05;
        app.settings_changed_at = None;
        let input =
            egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 900.0))), time: Some(*time), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        out.textures_delta.clear();
        app.settings_changed_at = None;
    }

    fn fresh(ctx: &egui::Context) -> App {
        let mut app = App::new(ctx, Vec::new());
        app.settings = crate::settings::Settings::default();
        app
    }

    #[test]
    fn a_real_cut_takes_its_sheet_and_a_dry_run_nothing() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("vinyl".into()), 0.0);
        crate::stock::set_material(&mut app.settings.stock, "vinyl", Some(Stock::sheets("", 6)));
        let takes = app.design_cut_takes(None, false);
        assert_eq!(takes, [crate::stock::Take::mat("vinyl", 304.8)]);
        assert_eq!(app.design_cut_needs(), takes);
        // Done: a sheet comes off, and the panel shows it.
        app.track(7, takes.clone(), &takes);
        app.job_ended(7, true, 0.0);
        assert_eq!(crate::stock::of_material(&app.settings.stock, "vinyl").map(|s| s.left), Some(Left::Sheets(5)));
        assert!(app.toasts.items().iter().any(|t| t.message.contains("running low")), "five is low");
        // Stopped part way, nothing does.
        app.track(8, takes.clone(), &takes);
        app.job_ended(8, false, 0.0);
        assert!(app.tracked.is_empty());
        assert_eq!(crate::stock::of_material(&app.settings.stock, "vinyl").map(|s| s.amount()), Some(5.0));
        // From the roll, the length it reaches, with the lead and margin.
        app.doc_mut().unwrap().edit_design("", 0.0, |d| d.set_mat(crate::cutter::gpgl::Mat::None));
        let used = crate::design::mats::roll_used(app.doc().unwrap().design().unwrap());
        assert_eq!(app.design_cut_takes(None, false), [crate::stock::Take::roll("vinyl", used)]);
        // Short of what it needs: said before it starts.
        crate::stock::set_material(&mut app.settings.stock, "vinyl", Some(Stock::roll("", 15.0, 304.8)));
        let needs = app.design_cut_needs();
        app.track(9, needs.clone(), &needs);
        assert!(app.toasts.items().iter().any(|t| t.message.starts_with("This takes")), "warned");
        app.mode = Mode::Cut;
        frame(&ctx, &mut app, &mut time);
    }

    #[test]
    fn a_printed_design_takes_nothing_more_to_cut() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("card-stock".into()), 0.0);
        let sel = app.doc().unwrap().view.selection.clone();
        app.doc_mut().unwrap().edit_design("", 0.0, |d| {
            for s in d.shapes.iter_mut().filter(|s| sel.contains(&s.id)) {
                s.print = true;
            }
        });
        assert!(app.design_cut_takes(None, false).is_empty() && app.design_cut_needs().is_empty());
    }

    #[test]
    fn home_and_the_panels_show_the_stock() {
        let ctx = egui::Context::default();
        let mut app = fresh(&ctx);
        let mut time = 0.0;
        crate::stock::set_material(&mut app.settings.stock, "vinyl", Some(Stock::sheets("", 2)));
        app.settings.print.paper.stock = Some(Stock::sheets("", 40));
        assert_eq!(crate::stock::running_low(&app.settings), [("Adhesive vinyl".to_owned(), "2 sheets".to_owned())]);
        assert_eq!(super::low_text(&app.settings.stock, "vinyl").as_deref(), Some("2 sheets left"));
        frame(&ctx, &mut app, &mut time);
        app.pending.push("design.add_square".into());
        frame(&ctx, &mut app, &mut time);
        app.choose_material(Some("vinyl".into()), 0.0);
        for mode in [Mode::Cut, Mode::Print] {
            app.mode = mode;
            frame(&ctx, &mut app, &mut time);
        }
        app.pending.push("file.new".into());
        frame(&ctx, &mut app, &mut time);
        for mode in [Mode::Cut, Mode::Print] {
            app.mode = mode;
            frame(&ctx, &mut app, &mut time);
        }
    }
}
