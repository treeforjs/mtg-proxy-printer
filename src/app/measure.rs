//! Measuring colour with a scanner: print the colour chart, scan it (and real cards beside its
//! reference card), and keep what's found for the paper in the printer.

use std::collections::BTreeSet;
use std::path::PathBuf;

use egui::{Rect, RichText, Sense, Ui, vec2};

use craft_ui::tokens::{space, type_size};
use craft_ui::{Tip, Toast, Tokens, Variant};

use super::dialogs::{modal_frame, title};
use super::inspector::warning;
use super::jobs::{DialogPurpose, Msg};
use super::{App, CutKind, IMAGE_EXTENSIONS, temp_pdf};
use crate::colorcal::{self, ChartRecord, Measurement};
use crate::layout::{LayoutSettings, compute_layout};
use crate::printing;
use crate::scanner::{self, Scanner};

/// Which scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanOf {
    /// A blank sheet of the paper over the whole glass, to calibrate the lamp.
    Blank,
    /// The printed colour chart.
    Chart,
    /// Real cards beside the reference card cut from the chart.
    Cards,
}

impl ScanOf {
    fn key(self) -> &'static str {
        match self {
            ScanOf::Blank => "blank",
            ScanOf::Chart => "chart",
            ScanOf::Cards => "cards",
        }
    }

    fn doing(self) -> &'static str {
        match self {
            ScanOf::Blank => "Scanning the blank sheet",
            ScanOf::Chart => "Scanning the colour chart",
            ScanOf::Cards => "Scanning the cards",
        }
    }
}

/// The measurement dialog's state.
#[derive(Default)]
pub struct Measure {
    /// The project's cards you own a real copy of (indices into its cards).
    picked: BTreeSet<usize>,
    scanners: Option<Result<Vec<Scanner>, String>>,
    scanner: usize,
    chart_scan: Option<PathBuf>,
    cards_scan: Option<PathBuf>,
    result: Option<Measurement>,
    /// What calibrating the lamp found, this time the dialog was open.
    lamp_report: Option<Vec<String>>,
    /// A chart waiting for the place to save its PDF.
    saving: Option<ChartRecord>,
}

enum Action {
    PrintChart,
    SaveChart,
    LookForScanners,
    Scan(ScanOf),
    OpenScan(ScanOf),
    CutReference,
    ForgetLamp,
    Measure,
    EvenAny(bool),
    Apply,
    Close,
}

fn muted(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add(egui::Label::new(RichText::new(text).size(type_size::SMALL).color(t.text_muted)).wrap());
}

fn step(ui: &mut Ui, number: &str, text: &str, t: &Tokens) {
    ui.add_space(space::MD);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 11.0, t.accent_soft);
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, number, craft_ui::fonts::semibold(ui.ctx(), type_size::SMALL), t.accent_text);
        ui.label(RichText::new(text).font(craft_ui::fonts::semibold(ui.ctx(), type_size::BODY)).color(t.text));
    });
    ui.add_space(space::XS);
}

fn done(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        craft_ui::icons::paint(ui, Rect::from_center_size(r.center(), vec2(16.0, 16.0)), "circle-check", t.success);
        ui.label(RichText::new(text).size(type_size::SMALL).color(t.text));
    });
}

/// The scanner to start with: an Epson, then any flatbed, then the first.
pub(super) fn preferred(list: &[Scanner]) -> usize {
    list.iter()
        .position(|s| s.label.to_lowercase().contains("epson"))
        .or_else(|| list.iter().position(|s| s.label.to_lowercase().contains("flatbed")))
        .unwrap_or(0)
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl App {
    pub(super) fn open_measure(&mut self, ctx: &egui::Context) {
        if self.measure.is_none() {
            // The cards on the last chart, ticked again.
            let on_chart: Vec<PathBuf> = self.settings.print.paper.chart.iter().flat_map(|c| c.cards.iter().map(|c| c.image.clone())).collect();
            let picked = self.doc().map_or_else(BTreeSet::new, |d| {
                let mut picked = BTreeSet::new();
                for img in &on_chart {
                    if let Some(i) = d.project.cards.iter().position(|c| &c.image == img) {
                        picked.insert(i);
                    }
                }
                picked
            });
            self.measure = Some(Measure { picked, ..Measure::default() });
            self.look_for_scanners(ctx);
        }
    }

    /// Open the dialog with scans already made, and measure them (for screenshots).
    pub(super) fn measure_scans(&mut self, ctx: &egui::Context, chart: PathBuf, cards: Option<PathBuf>) {
        self.open_measure(ctx);
        if let Some(m) = &mut self.measure {
            (m.chart_scan, m.cards_scan) = (Some(chart), cards);
        }
        self.run_measure(ctx);
    }

    fn look_for_scanners(&mut self, ctx: &egui::Context) {
        if let Some(m) = &mut self.measure {
            m.scanners = None;
        }
        self.jobs.spawn(ctx, "Looking for scanners", false, |r| {
            r.send(Msg::Scanners(scanner::list()));
            Ok(())
        });
    }

    pub(super) fn scanners_found(&mut self, found: Result<Vec<Scanner>, String>) {
        if let Some(m) = &mut self.measure {
            m.scanner = preferred(found.as_deref().unwrap_or_default());
            m.scanners = Some(found);
        }
    }

    pub(super) fn scanned(&mut self, ctx: &egui::Context, of: ScanOf, path: PathBuf) {
        if let Some(m) = &mut self.measure {
            m.result = None;
            match of {
                ScanOf::Blank => {}
                ScanOf::Chart => m.chart_scan = Some(path.clone()),
                ScanOf::Cards => m.cards_scan = Some(path.clone()),
            }
        }
        if of == ScanOf::Blank {
            self.calibrate_lamp(ctx, path);
        }
    }

    fn calibrate_lamp(&mut self, ctx: &egui::Context, path: PathBuf) {
        let paper = self.settings.print.paper.name.clone();
        self.jobs.spawn(ctx, "Calibrating the lamp", false, move |r| {
            r.progress("Measuring the lamp's light across the glass", None);
            let (map, report) = crate::lamp::calibrate(&colorcal::load_scan(&path)?, colorcal::now())?;
            r.send(Msg::LampCalibrated { paper, map: Box::new(map), report });
            Ok(())
        });
    }

    pub(super) fn lamp_calibrated(&mut self, paper: &str, map: crate::lamp::LampMap, report: Vec<String>, now: f64) {
        if self.settings.print.paper.name != paper {
            return;
        }
        self.settings.print.paper.lamp = Some(map);
        self.settings_touched(now);
        if let Some(m) = &mut self.measure {
            // A measurement made before is out of date.
            m.result = None;
            m.lamp_report = Some(report);
        }
        self.toasts.push(Toast::success(format!("The scanner's lamp is calibrated for {paper}.")));
    }

    pub(super) fn measured(&mut self, m: Measurement) {
        if let Some(d) = &mut self.measure {
            d.result = Some(m);
        }
    }

    /// The chart was printed or saved: keep what it was made with, for reading its scan.
    pub(super) fn chart_made(&mut self, record: ChartRecord, paper: &str, now: f64) {
        if self.settings.print.paper.name == paper {
            self.settings.print.paper.chart = Some(record);
            self.settings_touched(now);
        }
        if let Some(m) = &mut self.measure {
            (m.chart_scan, m.cards_scan, m.result) = (None, None, None);
        }
    }

    fn chart_record(&self, picked: &BTreeSet<usize>) -> Result<ChartRecord, String> {
        let check = self.settings.print.paper.color;
        match self.doc() {
            Some(d) => colorcal::chart_for(&d.project, &picked.iter().copied().collect::<Vec<_>>(), check),
            None => {
                let record = ChartRecord { layout: LayoutSettings::default(), check, cards: Vec::new() };
                record.page()?;
                Ok(record)
            }
        }
    }

    fn print_chart(&mut self, ctx: &egui::Context, picked: &BTreeSet<usize>) {
        let record = match self.chart_record(picked) {
            Ok(r) => r,
            Err(e) => return self.toasts.push(Toast::error(e)),
        };
        let print = self.settings.print.clone();
        self.jobs.spawn(ctx, "Printing", false, move |r| {
            r.progress("Preparing the colour chart", None);
            let media = record.page()?.paper.cups_media;
            let path = temp_pdf("colour-chart", &colorcal::chart_pdf(&record)?)?;
            let job = printing::print_pdf(&path, &print, media, "Colour chart", 1).map_err(|e| e.to_string())?;
            let paper = print.paper.name.clone();
            let message = format!("Sent the colour chart to the printer (job {job}). Let it dry, then scan the whole sheet.");
            r.send(Msg::ChartMade { record, paper, message });
            Ok(())
        });
    }

    pub(super) fn save_chart_to(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Some(record) = self.measure.as_mut().and_then(|m| m.saving.take()) else { return };
        let path = if path.extension().is_some() { path } else { path.with_extension("pdf") };
        let paper = self.settings.print.paper.name.clone();
        self.jobs.spawn(ctx, "Saving", false, move |r| {
            let bytes = colorcal::chart_pdf(&record)?;
            std::fs::write(&path, bytes).map_err(|e| format!("Couldn't write {}: {e}", path.display()))?;
            let message = format!("Saved {}. Print it at 100% on {paper}, with the printer set as for cards.", file_name(&path));
            r.send(Msg::ChartMade { record, paper, message });
            Ok(())
        });
    }

    fn scan(&mut self, ctx: &egui::Context, of: ScanOf) {
        let Some(device) = self.measure.as_ref().and_then(|m| {
            let list = m.scanners.as_ref()?.as_ref().ok()?;
            list.get(m.scanner).map(|s| s.device.clone())
        }) else {
            return;
        };
        let Some(dir) = crate::paths::data_dir().map(|d| d.join("scans")) else { return };
        let safe: String = self.settings.print.paper.name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let path = dir.join(format!("{}-{safe}-{}.png", of.key(), colorcal::now()));
        self.jobs.spawn(ctx, "Scanning", false, move |r| {
            r.progress(of.doing(), None);
            std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make a folder for scans: {e}"))?;
            scanner::scan(&device, &path)?;
            r.send(Msg::Scanned { of, path });
            Ok(())
        });
    }

    fn run_measure(&mut self, ctx: &egui::Context) {
        let paper = &self.settings.print.paper;
        let (Some(record), Some(m)) = (paper.chart.clone(), self.measure.as_ref()) else { return };
        let Some(chart_scan) = m.chart_scan.clone() else { return };
        let cards_scan = m.cards_scan.clone().filter(|_| !record.cards.is_empty());
        let previous = paper.measured.clone();
        let even_any = self.settings.scan.even_any;
        let lamp = paper.lamp.clone();
        self.jobs.spawn(ctx, "Measuring", false, move |r| {
            r.progress("Reading the chart", None);
            let evening = colorcal::Evening { calibration: lamp.as_ref(), any_amount: even_any };
            let chart = colorcal::read_chart(&colorcal::load_scan(&chart_scan)?, &record, &evening)?;
            let cards = match cards_scan {
                Some(p) => {
                    r.progress("Reading the real cards", None);
                    Some(colorcal::read_cards(&colorcal::load_scan(&p)?, &record, &chart, &evening)?)
                }
                None => None,
            };
            let m = colorcal::fit(&record, &chart, cards.as_ref(), previous.as_ref(), colorcal::now())?;
            r.send(Msg::Measured(Box::new(m)));
            Ok(())
        });
    }

    pub(super) fn measure_dialog(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(mut m) = self.measure.take() else { return };
        let paper = self.settings.print.paper.clone();
        let (layout, cards) = match self.doc() {
            Some(d) => (d.project.layout.clone(), d.project.cards.clone()),
            None => (LayoutSettings::default(), Vec::new()),
        };
        let room = compute_layout(&layout).map_or(0, |l| ChartRecord::room(&l));
        let page_problem = ChartRecord { layout, ..Default::default() }.page().err();
        let (printing, scanning, measuring, cutting) =
            (self.jobs.is_running("Printing"), self.jobs.is_running("Scanning"), self.jobs.is_running("Measuring"), self.cutting());
        let calibrating = self.jobs.is_running("Calibrating the lamp");
        let mut number = 0;
        let mut next = || {
            number += 1;
            number.to_string()
        };
        let has_scanner = m.scanners.as_ref().and_then(|s| s.as_ref().ok()).is_some_and(|l| !l.is_empty());
        let chart = paper.chart.clone();
        let mut action = None;
        let r = egui::Modal::new(egui::Id::new("measure-colour")).frame(modal_frame(t)).show(ctx, |ui| {
            ui.set_width(560.0);
            title(ui, &format!("Measure colour on {}", paper.name), t);
            muted(
                ui,
                "Print a chart of colour squares, with proxies of cards you own, and scan it. Every square is read against the paper under the scanner's lamp, so the lamp's light and the paper's tint drop out. Each paper is measured on its own.",
                t,
            );
            let report_room = if m.result.is_some() { 230.0 } else { 0.0 };
            let max_h = (ui.ctx().content_rect().height() - 260.0 - report_room).max(220.0);
            egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                step(ui, &next(), "Calibrate the scanner's lamp", t);
                muted(
                    ui,
                    &format!(
                        "Once for each paper: lay a blank sheet of {} over the whole glass, close the lid, and scan it. The lamp is a bar across the glass that lights every row of a scan the same way, so a blank sheet shows its pattern exactly. Optional, but it makes every measurement on this paper more exact.",
                        paper.name
                    ),
                    t,
                );
                match &paper.lamp {
                    Some(l) => {
                        ui.horizontal(|ui| {
                            done(
                                ui,
                                &format!("Calibrated on {}: the light varied by {:.1}% along the lamp.", colorcal::date_label(l.at), l.unevenness * 100.0),
                                t,
                            );
                            if craft_ui::button(ui, "Forget", Variant::Ghost).clicked() {
                                action = Some(Action::ForgetLamp);
                            }
                        });
                    }
                    None => muted(ui, "Not calibrated: the light is worked out from the paper round the chart's cards.", t),
                }
                if let Some(report) = &m.lamp_report {
                    for line in report {
                        ui.add(egui::Label::new(RichText::new(format!("\u{2022} {line}")).size(type_size::SMALL).color(t.text)).wrap());
                    }
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(has_scanner && !scanning && !calibrating, |ui| {
                        let label = if calibrating { "Calibrating\u{2026}" } else { "Scan a blank sheet" };
                        if craft_ui::button_with_icon(ui, Some("scan"), label, Variant::Secondary).clicked() {
                            action = Some(Action::Scan(ScanOf::Blank));
                        }
                    });
                    ui.add_enabled_ui(!calibrating, |ui| {
                        if craft_ui::button_with_icon(ui, Some("folder-open"), "Open a scan\u{2026}", Variant::Ghost).clicked() {
                            action = Some(Action::OpenScan(ScanOf::Blank));
                        }
                    });
                });

                step(ui, &next(), "Print the colour chart", t);
                if let Some(problem) = &page_problem {
                    warning(ui, problem, t);
                }
                if cards.is_empty() {
                    muted(ui, "To compare proxies with real cards, open a project with cards you own and pick them here.", t);
                } else {
                    muted(ui, "Pick cards you own a real copy of: the same printing, not foil. The chart prints a proxy of each, to match to the real thing.", t);
                    egui::ScrollArea::vertical().id_salt("measure-cards").max_height(140.0).show(ui, |ui| {
                        let mut seen = Vec::new();
                        for (i, c) in cards.iter().enumerate() {
                            if seen.contains(&&c.image) {
                                continue;
                            }
                            seen.push(&c.image);
                            let mut on = m.picked.contains(&i);
                            let label = match (&c.set, &c.number) {
                                (Some(s), Some(n)) => format!("{} ({} {n})", c.name, s.to_uppercase()),
                                _ => c.name.clone(),
                            };
                            ui.add_enabled_ui(on || m.picked.len() < room, |ui| {
                                if ui.checkbox(&mut on, label).changed() {
                                    if on {
                                        m.picked.insert(i);
                                    } else {
                                        m.picked.remove(&i);
                                    }
                                }
                            });
                        }
                    });
                    muted(ui, &format!("{} of {room} picked.", m.picked.len()), t);
                }
                if let Some(c) = &chart {
                    let real = match c.cards.len() {
                        0 => "no real cards".to_owned(),
                        1 => "1 real card".to_owned(),
                        n => format!("{n} real cards"),
                    };
                    muted(ui, &format!("A chart with {real} was printed on this paper. Printing another replaces it."), t);
                }
                ui.add_space(space::XS);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!printing && page_problem.is_none(), |ui| {
                        if craft_ui::button_with_icon(ui, Some("printer"), "Print chart", Variant::Secondary).clicked() {
                            action = Some(Action::PrintChart);
                        }
                    });
                    ui.add_enabled_ui(page_problem.is_none(), |ui| {
                        if craft_ui::button_with_icon(ui, Some("file-output"), "Save PDF\u{2026}", Variant::Ghost).clicked() {
                            action = Some(Action::SaveChart);
                        }
                    });
                });

                step(ui, &next(), "Scan the chart", t);
                muted(ui, "Once the ink is dry, lay the whole sheet on the glass, printed side down, and close the lid.", t);
                ui.horizontal(|ui| match &m.scanners {
                    None => muted(ui, "Looking for scanners\u{2026}", t),
                    Some(Err(e)) => {
                        warning(ui, e, t);
                        if craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked() {
                            action = Some(Action::LookForScanners);
                        }
                    }
                    Some(Ok(list)) if list.is_empty() => {
                        muted(ui, "No scanner found. You can still open scans made another way, with the scanner's automatic adjustments off.", t);
                        if craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked() {
                            action = Some(Action::LookForScanners);
                        }
                    }
                    Some(Ok(list)) => {
                        let current = list.get(m.scanner).map_or("", |s| s.label.as_str()).to_owned();
                        egui::ComboBox::from_id_salt("scanner").selected_text(current).width(300.0).show_ui(ui, |ui| {
                            for (i, s) in list.iter().enumerate() {
                                ui.selectable_value(&mut m.scanner, i, &s.label);
                            }
                        });
                        if craft_ui::icon_button(ui, "rotate-cw", &Tip::new("Look for scanners again"), false).clicked() {
                            action = Some(Action::LookForScanners);
                        }
                    }
                });
                let scan_buttons = |ui: &mut Ui, of: ScanOf, label: &str, action: &mut Option<Action>| {
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(chart.is_some() && has_scanner && !scanning, |ui| {
                            if craft_ui::button_with_icon(ui, Some("scan"), label, Variant::Secondary).clicked() {
                                *action = Some(Action::Scan(of));
                            }
                        });
                        ui.add_enabled_ui(chart.is_some(), |ui| {
                            if craft_ui::button_with_icon(ui, Some("folder-open"), "Open a scan\u{2026}", Variant::Ghost).clicked() {
                                *action = Some(Action::OpenScan(of));
                            }
                        });
                    });
                };
                scan_buttons(ui, ScanOf::Chart, "Scan the chart", &mut action);
                if let Some(p) = &m.chart_scan {
                    done(ui, &file_name(p), t);
                }

                if chart.as_ref().is_some_and(|c| !c.cards.is_empty()) {
                    step(ui, &next(), "Scan your real cards", t);
                    muted(
                        ui,
                        "Cut out the reference card (the card of squares, first on the chart) with the Cameo or scissors. Lay it on the glass with your real cards, a little apart, and close the lid.",
                        t,
                    );
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(!cutting, |ui| {
                            if craft_ui::button_with_icon(ui, Some("scissors"), "Cut it out", Variant::Ghost).clicked() {
                                action = Some(Action::CutReference);
                            }
                        });
                    });
                    scan_buttons(ui, ScanOf::Cards, "Scan the cards", &mut action);
                    if let Some(p) = &m.cards_scan {
                        done(ui, &file_name(p), t);
                    }
                }

                step(ui, &next(), "Measure", t);
                if paper.lamp.is_some() {
                    muted(ui, "With the lamp calibrated, any amount of unevenness is evened out.", t);
                } else {
                    let mut even_any = self.settings.scan.even_any;
                    if ui.checkbox(&mut even_any, "Even out the lamp's light, however uneven").changed() {
                        action = Some(Action::EvenAny(even_any));
                    }
                    muted(
                        ui,
                        if even_any {
                            "Light that varies a lot usually means the lid was open or the sheet wasn't flat; the report says how much there was."
                        } else {
                            "Light that varies more than 8% over the glass is left as it is: that much usually means the lid was open or the sheet wasn't flat."
                        },
                        t,
                    );
                }
                ui.add_space(space::SM);
                ui.add_enabled_ui(chart.is_some() && m.chart_scan.is_some() && !measuring, |ui| {
                    if craft_ui::button_with_icon(ui, Some("gauge"), if measuring { "Measuring\u{2026}" } else { "Measure" }, Variant::Secondary).clicked() {
                        action = Some(Action::Measure);
                    }
                });
            });
            if let Some(res) = &m.result {
                ui.add_space(space::SM);
                egui::Frame::NONE
                    .fill(t.surface)
                    .stroke(egui::Stroke::new(1.0, t.border))
                    .corner_radius(egui::CornerRadius::same(craft_ui::tokens::radius::MD))
                    .inner_margin(egui::Margin::same(space::MD as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().id_salt("measure-report").max_height(report_room - 30.0).show(ui, |ui| {
                            for line in &res.reading.report {
                                ui.add(egui::Label::new(RichText::new(format!("\u{2022} {line}")).size(type_size::SMALL).color(t.text)).wrap());
                            }
                        });
                    });
            }
            ui.add_space(space::MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if m.result.is_some() && craft_ui::button(ui, &format!("Use for {}", paper.name), Variant::Primary).clicked() {
                    action = Some(Action::Apply);
                }
                if craft_ui::button(ui, "Close", Variant::Secondary).clicked() {
                    action = Some(Action::Close);
                }
            });
        });
        if action.is_none() && r.should_close() {
            action = Some(Action::Close);
        }
        let now = ctx.input(|i| i.time);
        match action {
            Some(Action::Close) => return,
            Some(Action::PrintChart) => self.print_chart(ctx, &m.picked),
            Some(Action::SaveChart) => match self.chart_record(&m.picked) {
                Ok(record) => {
                    m.saving = Some(record);
                    let file = format!("Colour chart - {}.pdf", paper.name);
                    self.jobs.dialog(ctx, DialogPurpose::SaveChartPdf, move || {
                        rfd::FileDialog::new()
                            .set_title("Save colour chart")
                            .set_file_name(file)
                            .add_filter("PDF", &["pdf"])
                            .save_file()
                            .into_iter()
                            .collect()
                    });
                }
                Err(e) => self.toasts.push(Toast::error(e)),
            },
            Some(Action::LookForScanners) => {
                self.measure = Some(m);
                self.look_for_scanners(ctx);
                return;
            }
            Some(Action::Scan(of)) => {
                self.measure = Some(m);
                self.scan(ctx, of);
                return;
            }
            Some(Action::OpenScan(of)) => self.jobs.dialog(ctx, DialogPurpose::OpenScan(of), || {
                rfd::FileDialog::new().set_title("Open a scan").add_filter("Images", &IMAGE_EXTENSIONS).pick_file().into_iter().collect()
            }),
            Some(Action::CutReference) => {
                self.measure = Some(m);
                self.cut(ctx, CutKind::Reference);
                return;
            }
            Some(Action::ForgetLamp) => {
                self.settings.print.paper.lamp = None;
                m.lamp_report = None;
                m.result = None;
                self.settings_touched(now);
            }
            Some(Action::Measure) => {
                m.result = None;
                self.measure = Some(m);
                self.run_measure(ctx);
                return;
            }
            Some(Action::EvenAny(on)) => {
                self.settings.scan.even_any = on;
                self.settings_touched(now);
                // A measurement already made is made again the new way.
                if m.result.is_some() && !measuring {
                    m.result = None;
                    self.measure = Some(m);
                    self.run_measure(ctx);
                    return;
                }
            }
            Some(Action::Apply) => {
                if let Some(res) = m.result.take() {
                    let p = &mut self.settings.print.paper;
                    p.color = res.color;
                    p.measured = Some(res.reading);
                    let name = p.name.clone();
                    self.settings_touched(now);
                    self.toasts.push(Toast::success(format!("Measured colour saved for {name}. Cards printed on it use it from now on.")));
                }
                return;
            }
            None => {}
        }
        self.measure = Some(m);
    }
}

/// The reference card of the chart last printed on the paper, as a cut job.
pub(super) fn reference_cut(app: &App) -> Result<crate::cutter::CutJob, String> {
    let record = app.settings.print.paper.chart.as_ref().ok_or("Print the colour chart first.")?;
    colorcal::chart_cut_job(record, &app.settings.cut)
}

/// Shown in the Colour section: what's been measured on the paper.
pub(super) fn status(paper: &printing::Paper) -> String {
    let measured = match (&paper.measured, paper.color.measured.is_some()) {
        (Some(r), true) => {
            let against = match r.cards {
                0 => String::new(),
                1 => ", against 1 real card".to_owned(),
                n => format!(", against {n} real cards"),
            };
            format!("Measured with the scanner on {}{against}.", colorcal::date_label(r.at))
        }
        _ => format!("Not measured on {} yet.", paper.name),
    };
    match &paper.lamp {
        Some(l) => format!("{measured} Scanner lamp calibrated on {}.", colorcal::date_label(l.at)),
        None => measured,
    }
}
