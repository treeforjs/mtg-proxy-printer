//! Background work (looking up cards, building PDFs, printing, cutting, file dialogs), so the
//! window never freezes. Workers report back through a channel the app drains every frame.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use crate::cutter::{CutterInfo, FoundCutter};
use crate::printing::Printers;
use crate::project::CardEntry;
use crate::scryfall::SearchPage;

/// What a dialog was opened for, so its answer goes to the right place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogPurpose {
    OpenProject,
    SaveProject { doc: u64, then_close: bool },
    AddImages { doc: u64 },
    ImportList { doc: u64 },
    ReplaceImage { doc: u64, entry: usize },
    SavePdf { doc: u64 },
    SaveCalibrationPdf { doc: u64 },
    SaveBackTestPdf,
    ImportCollection,
    PlaytestArt,
    BackImage,
    SaveList { doc: u64, format: crate::export::ListFormat },
    SaveChartPdf,
    OpenScan(super::measure::ScanOf),
    OpenDrawingScan,
    ImportOutlines { doc: u64 },
    PatternPicture { doc: u64 },
    ExportDesign { doc: u64, how: crate::design::export::Export },
    DesignList { doc: u64 },
    SaveHistory,
}

#[derive(Debug)]
pub enum Msg {
    Progress {
        job: u64,
        text: String,
        fraction: Option<f32>,
    },
    Finished {
        job: u64,
    },
    Failed {
        job: u64,
        message: String,
    },
    /// A page of a card's printings, for the printing picker.
    PrintingsFound {
        generation: u64,
        page: SearchPage,
        more: bool,
    },
    PrintingsFailed {
        generation: u64,
        message: String,
    },
    /// A printing chosen in the picker, its images downloaded (or why they couldn't be).
    PrintingChosen {
        doc: u64,
        entry: usize,
        name: String,
        card: crate::scryfall::SearchCard,
        faces: Result<Vec<(String, std::path::PathBuf)>, String>,
    },
    /// The cubes of a Cube Cobra profile pasted in the Add cards dialog.
    CubesFound {
        doc: u64,
        text: String,
        profile: crate::import::CubeProfile,
    },
    CardsFound {
        doc: u64,
        entries: Vec<CardEntry>,
        missing: Vec<String>,
        skipped: usize,
        /// Basic lands left out, counting copies.
        basics: u32,
        /// Copies left out as you own them.
        owned: u32,
        title: Option<String>,
        /// Where the cards came from, for a project that had none.
        source: Option<crate::project::DeckSource>,
        /// Scryfall couldn't be reached: they came from the cards downloaded for offline use,
        /// and `missing` aren't among them.
        offline: bool,
    },
    /// The latest release, or why it couldn't be found.
    LatestRelease(Result<crate::updates::Release, String>),
    /// Scryfall's sets, to choose one to download for offline use.
    OfflineSets(Result<Vec<crate::offline::SetInfo>, String>),
    /// A Cube Cobra cube looked up to download for offline use, by the link typed.
    OfflineCube {
        text: String,
        found: Result<super::offline::Cube, String>,
    },
    /// What a download for offline use came to.
    OfflineDone(Result<crate::offline::Summary, String>),
    /// A project's low-ink copy, to open as a new project.
    LowInkCopy {
        title: String,
        copy: Box<crate::lowink::LowInk>,
    },
    /// A card project's sets and colours, to label dividers by, and why Scryfall couldn't
    /// say, if it couldn't.
    DeckLabels {
        doc: u64,
        labels: crate::design::games::DeckLabels,
        error: Option<String>,
    },
    /// What getting a new version came to.
    UpdateDone {
        release: crate::updates::Release,
        done: Result<crate::updates::Outcome, String>,
    },
    /// How a project's deck has changed since the cards were found.
    DeckChanged {
        doc: u64,
        changes: crate::project::DeckChanges,
    },
    /// Tokens and the like that a project's cards make; `fill` puts only as many as fit in
    /// the last sheet's empty spots.
    TokensFound {
        doc: u64,
        entries: Vec<CardEntry>,
        fill: bool,
    },
    /// A page of Scryfall search results; `generation` tells stale answers apart.
    SearchResults {
        generation: u64,
        page: SearchPage,
        more: bool,
    },
    SearchFailed {
        generation: u64,
        message: String,
    },
    /// A card picked from search results, its images downloaded.
    SearchAdded {
        doc: u64,
        entries: Vec<CardEntry>,
    },
    Saved {
        message: String,
    },
    /// Something sent to the printer, with what to do next as (button label, command).
    Sent {
        message: String,
        next: Option<(&'static str, &'static str)>,
        /// It was a colour test, which ticks off that step of the setup checklist.
        color_test: bool,
    },
    Printed {
        doc: u64,
        message: String,
        /// What to do next, as (button label, command): print the backs once the fronts are out.
        next: Option<(&'static str, &'static str)>,
        /// Which side of which sheets (0-based) went to the printer.
        sides: crate::pdf::Sides,
        sheets: std::ops::Range<usize>,
    },
    CutterConnected(CutterInfo),
    /// The cutter wants the mat: what to say about loading it.
    LoadMedia(String),
    /// The cutter found the marks and waits to go on.
    MarksFound,
    SheetCut {
        doc: u64,
        sheet: Option<usize>,
    },
    /// A test cut is done: a kiss cut's, or one right through.
    TestCut {
        kiss: bool,
    },
    /// A mat of the design in `doc` is cut.
    MatCut {
        doc: u64,
        cut: Box<super::design::MatCut>,
    },
    Cutters(Result<Vec<FoundCutter>, String>),
    Printers(Result<Printers, String>),
    PrinterInfo {
        queue: String,
        info: Result<crate::printing::PrinterInfo, String>,
    },
    Scanners(Result<Vec<crate::scanner::Scanner>, String>),
    Scanned {
        of: super::measure::ScanOf,
        path: PathBuf,
    },
    Measured(Box<crate::colorcal::Measurement>),
    /// A drawing scanned (or a scan opened) to trace into a design, cropped to the drawing.
    DrawingScanned(Box<crate::design::scan::Scanned>),
    /// A PDF, Illustrator or EPS file of several pages read, to choose one of.
    PdfPages {
        doc: u64,
        path: PathBuf,
        pdf: Box<crate::design::pdf_import::Pdf>,
    },
    /// A page of one read, to bring into the design.
    PdfPage {
        doc: u64,
        path: PathBuf,
        number: usize,
        pages: usize,
        imported: Box<crate::design::import::Imported>,
    },
    /// How much ink images take, for what a run costs.
    InkMeasured(Vec<(PathBuf, f64)>),
    /// The lamp calibrated from a blank sheet of the paper named, and what was found.
    LampCalibrated {
        paper: String,
        map: Box<crate::lamp::LampMap>,
        report: Vec<String>,
    },
    /// A colour chart printed or saved, made as `record` says, on the paper named.
    ChartMade {
        record: crate::colorcal::ChartRecord,
        paper: String,
        message: String,
    },
    Dialog {
        purpose: DialogPurpose,
        paths: Vec<PathBuf>,
    },
    /// A design nested on a worker: what it was, and what it became.
    Nested {
        doc: u64,
        before: Box<crate::design::Design>,
        after: Box<crate::design::Design>,
        report: crate::design::nest::Report,
    },
    /// One tile of a design cut, by number.
    TileCut {
        doc: u64,
        tile: usize,
    },
    /// A page of a design printed over several is cut.
    PageCut {
        doc: u64,
        cut: Box<super::design::PageCut>,
    },
    /// What each tool of cut `job` does, for the cut history.
    CutSteps {
        job: u64,
        steps: Vec<crate::history::Step>,
    },
}

#[derive(Clone, Debug)]
pub struct Running {
    pub id: u64,
    pub label: String,
    pub text: String,
    pub fraction: Option<f32>,
    pub cancel: Arc<AtomicBool>,
    pub cancellable: bool,
}

/// The sending half handed to a worker.
#[derive(Clone)]
pub struct Reporter {
    pub job: u64,
    tx: Sender<Msg>,
    ctx: egui::Context,
    pub cancel: Arc<AtomicBool>,
}

impl Reporter {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }

    pub fn progress(&self, text: impl Into<String>, fraction: Option<f32>) {
        self.send(Msg::Progress { job: self.job, text: text.into(), fraction });
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

pub struct Jobs {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    next: u64,
    pub running: Vec<Running>,
}

impl Default for Jobs {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, next: 1, running: Vec::new() }
    }
}

impl Jobs {
    /// Run `work` on a thread. Its Err becomes a Failed message; Ok a Finished one.
    pub fn spawn(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        cancellable: bool,
        work: impl FnOnce(&Reporter) -> Result<(), String> + Send + 'static,
    ) -> u64 {
        let id = self.next;
        self.next += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        self.running.push(Running { id, label: label.to_owned(), text: label.to_owned(), fraction: None, cancel: cancel.clone(), cancellable });
        let r = Reporter { job: id, tx: self.tx.clone(), ctx: ctx.clone(), cancel };
        let spawned = std::thread::Builder::new().name(format!("job-{id}")).spawn(move || {
            let m = match work(&r) {
                Ok(()) => Msg::Finished { job: r.job },
                Err(message) => Msg::Failed { job: r.job, message },
            };
            r.send(m);
        });
        if let Err(e) = spawned {
            let _ = self.tx.send(Msg::Failed { job: id, message: format!("Couldn't start a background task: {e}") });
        }
        id
    }

    /// Run `work` on a thread without showing it anywhere, and send what it gives.
    pub fn quietly(&self, ctx: &egui::Context, work: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("background".into()).spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    /// Ask a file dialog on a worker thread (the portal call blocks).
    pub fn dialog(&mut self, ctx: &egui::Context, purpose: DialogPurpose, ask: impl FnOnce() -> Vec<PathBuf> + Send + 'static) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new().name("file-dialog".into()).spawn(move || {
            let paths = ask();
            let _ = tx.send(Msg::Dialog { purpose, paths });
            ctx.request_repaint();
        });
    }

    pub fn is_running(&self, label: &str) -> bool {
        self.running.iter().any(|r| r.label == label)
    }

    pub fn cancel(&self, id: u64) {
        if let Some(r) = self.running.iter().find(|r| r.id == id) {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Messages that arrived since the last frame. Progress updates are applied here.
    pub fn drain(&mut self) -> Vec<Msg> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match &m {
                Msg::Progress { job, text, fraction } => {
                    if let Some(r) = self.running.iter_mut().find(|r| r.id == *job) {
                        r.text.clone_from(text);
                        r.fraction = *fraction;
                    }
                    continue;
                }
                Msg::Finished { job } | Msg::Failed { job, .. } => self.running.retain(|r| r.id != *job),
                _ => {}
            }
            out.push(m);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jobs_report_and_finish() {
        let ctx = egui::Context::default();
        let mut jobs = Jobs::default();
        let id = jobs.spawn(&ctx, "Test", false, |r| {
            r.progress("Halfway", Some(0.5));
            r.send(Msg::Saved { message: "ok".into() });
            Err("broke".into())
        });
        let mut got = Vec::new();
        for _ in 0..200 {
            got.extend(jobs.drain());
            if got.iter().any(|m| matches!(m, Msg::Failed { .. })) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(got.iter().any(|m| matches!(m, Msg::Saved { .. })));
        assert!(got.iter().any(|m| matches!(m, Msg::Failed { job, message } if *job == id && message == "broke")));
        assert!(jobs.running.is_empty());
    }
}
