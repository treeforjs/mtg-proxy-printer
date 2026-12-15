//! The cut history: each real cut and print, with when it was, what it was of, the material,
//! the settings each tool cut with, how long it took and how it ended, and a note of your own
//! on how it went. Saved as `history.json` in the app's data folder (see
//! `docs/file-format.md`), the newest [`MAX_JOBS`] kept.
//!
//! Dry runs aren't kept: the history is of what really went through the cutter or the
//! printer.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cutter::gpgl::CutSettings;
use crate::cutter::tools::ToolKind;
use crate::fileformat::{self, Kind, Problem, Unknown};

/// The most jobs kept: the oldest go as new ones come.
pub const MAX_JOBS: usize = 1000;
/// The longest note kept, in characters.
pub const MAX_NOTE: usize = 1000;

/// Every job kept, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub jobs: Vec<Job>,
    /// What a history saved by a newer version of the app had that this one doesn't know, to
    /// save with the rest.
    #[serde(skip)]
    pub unknown: Unknown,
}

/// A cut or a print.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    /// Its own number, never given to another job.
    pub id: u64,
    pub kind: JobKind,
    /// When it started, in seconds since 1970.
    pub at: u64,
    /// How long it took, in seconds, from choosing it to its end.
    pub took: u64,
    /// The project or design's name, as its tab had it.
    pub name: String,
    /// Its file, if it had been saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
    /// What was cut or printed: "Mat 2 of 3", "Sheet 4", "The test card".
    pub what: String,
    /// The material it was cut from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<Named>,
    /// The paper it printed on, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<String>,
    /// Each tool's part, in the order they went.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
    /// The blade settings it was cut with, to use again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blade: Option<CutSettings>,
    pub ended: Ended,
    /// What went wrong, when it failed.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub problem: String,
    /// Your note on how it went.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Default for Job {
    fn default() -> Self {
        Self {
            id: 0,
            kind: JobKind::Cut,
            at: 0,
            took: 0,
            name: String::new(),
            file: None,
            what: String::new(),
            material: None,
            paper: None,
            steps: Vec::new(),
            blade: None,
            ended: Ended::Finished,
            problem: String::new(),
            note: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobKind {
    #[default]
    Cut,
    Print,
}

/// How a job ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ended {
    #[default]
    Finished,
    /// Stopped part way, by you.
    Stopped,
    /// Something went wrong: the job's `problem` says what.
    Failed,
}

impl Ended {
    pub fn label(self) -> &'static str {
        match self {
            Ended::Finished => "Finished",
            Ended::Stopped => "Stopped",
            Ended::Failed => "Failed",
        }
    }
}

/// A material by its id, and its name at the time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Named {
    pub id: String,
    pub name: String,
}

/// One tool's part in a cut: what it did and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// "Cutting", "Scoring the folds", "Drawing".
    pub doing: String,
    pub tool: ToolKind,
    pub holder: u32,
    pub force: u32,
    pub speed: u32,
    /// The AutoBlade's depth, when it set one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<u32>,
    pub passes: u32,
}

impl Default for Step {
    fn default() -> Self {
        Self { doing: String::new(), tool: ToolKind::Blade, holder: 1, force: 0, speed: 0, depth: None, passes: 1 }
    }
}

impl Step {
    /// "AutoBlade in holder 1: depth 7, force 30, speed 10, 2 passes".
    pub fn text(&self) -> String {
        let depth = self.depth.map_or_else(String::new, |d| format!("depth {d}, "));
        let passes = if self.passes == 1 { "1 pass".to_owned() } else { format!("{} passes", self.passes) };
        let tool = match (self.tool, self.depth) {
            (ToolKind::Blade, Some(_)) => "AutoBlade".to_owned(),
            (t, _) => capitalised(t.name()),
        };
        format!("{tool} in holder {}: {depth}force {}, speed {}, {passes}", self.holder, self.force, self.speed)
    }
}

/// What each stage of a cut does, with which tool and how.
pub fn steps(stages: &[crate::cutter::Stage]) -> Vec<Step> {
    stages
        .iter()
        .map(|s| {
            let c = &s.job.settings;
            let doing = if s.doing.is_empty() { "Cutting".to_owned() } else { s.doing.clone() };
            let depth = (s.tool == ToolKind::Blade && c.autoblade).then_some(c.depth);
            Step { doing, tool: s.tool, holder: c.tool_holder, force: c.force, speed: c.speed, depth, passes: c.passes.max(1) }
        })
        .collect()
}

fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

impl History {
    pub fn path() -> Option<PathBuf> {
        crate::paths::data_dir().map(|d| d.join("history.json"))
    }

    /// The saved history: none if there's none yet, or it can't be read.
    pub fn load() -> Self {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| Self::from_text(&t).ok()).unwrap_or_default()
    }

    /// A history from the text of its file, brought up to date if an older version of the app
    /// saved it.
    pub fn from_text(text: &str) -> Result<Self, Problem> {
        let (mut h, unknown) = fileformat::read::<History>(Kind::History, serde_json::from_str(text)?)?;
        h.unknown = unknown;
        Ok(h)
    }

    /// The text of its file.
    pub fn to_text(&self) -> Result<String, String> {
        fileformat::to_text(Kind::History, self, &self.unknown, false)
    }

    /// Save it, in the app's data folder.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("HOME isn't set.")?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = self.to_text()?;
        fileformat::save(path, Kind::History, text.as_bytes()).map(|_| ()).map_err(|e| format!("Couldn't save the cut history: {e}"))
    }

    /// Keep a job, with a number of its own; the oldest go once there are more than
    /// [`MAX_JOBS`]. Returns its number.
    pub fn add(&mut self, mut job: Job) -> u64 {
        job.id = self.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        job.note = trimmed_note(&job.note);
        let id = job.id;
        self.jobs.push(job);
        let over = self.jobs.len().saturating_sub(MAX_JOBS);
        self.jobs.drain(..over);
        id
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Job> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Every job as CSV, a row each, oldest first, for a spreadsheet.
    pub fn csv(&self) -> String {
        let mut out = String::from("Date,Time,Kind,Project,File,What,Material,Paper,Tools,Took (s),Ended,Problem,Note\n");
        for j in &self.jobs {
            let (date, time) = local_date_time(j.at);
            let kind = match j.kind {
                JobKind::Cut => "Cut",
                JobKind::Print => "Print",
            };
            let tools: Vec<String> = j.steps.iter().map(|s| format!("{}: {}", s.doing, s.text())).collect();
            let row = [
                date,
                time,
                kind.to_owned(),
                j.name.clone(),
                j.file.as_ref().map(|f| f.display().to_string()).unwrap_or_default(),
                j.what.clone(),
                j.material.as_ref().map(|m| m.name.clone()).unwrap_or_default(),
                j.paper.clone().unwrap_or_default(),
                tools.join("; "),
                j.took.to_string(),
                j.ended.label().to_owned(),
                j.problem.clone(),
                j.note.clone(),
            ];
            let cells: Vec<String> = row.iter().map(|c| csv_cell(c)).collect();
            out.push_str(&cells.join(","));
            out.push('\n');
        }
        out
    }
}

/// A note as it's kept: no longer than [`MAX_NOTE`] characters.
pub fn trimmed_note(note: &str) -> String {
    note.chars().take(MAX_NOTE).collect()
}

/// A CSV cell: in quotes, its own quotes doubled, when it has a comma, a quote or a line break.
fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_owned() }
}

/// The local date and time of `secs` since 1970, as "2026-12-15" and "14:03".
pub fn local_date_time(secs: u64) -> (String, String) {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(i64::try_from(secs).unwrap_or(0), 0).single() {
        Some(t) => (t.format("%Y-%m-%d").to_string(), t.format("%H:%M").to_string()),
        None => (crate::colorcal::date_label(secs), String::new()),
    }
}

/// When a job was, in the local time, as the history shows it: "Tue 15 Dec 2026, 14:03".
pub fn when_text(secs: u64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(i64::try_from(secs).unwrap_or(0), 0).single() {
        Some(t) => t.format("%a %-d %b %Y, %H:%M").to_string(),
        None => crate::colorcal::date_label(secs),
    }
}

/// How long a job took: "45 s", "4 min 12 s", "1 h 5 min".
pub fn took_text(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 if secs.is_multiple_of(60) => format!("{} min", secs / 60),
        60..3600 => format!("{} min {} s", secs / 60, secs % 60),
        _ => format!("{} h {} min", secs / 3600, secs % 3600 / 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(what: &str) -> Job {
        Job { at: 1_796_000_000, took: 252, name: "Birthday card".into(), what: what.into(), ..Job::default() }
    }

    #[test]
    fn jobs_are_numbered_and_the_oldest_go() {
        let mut h = History::default();
        assert_eq!(h.add(job("Mat 1 of 2")), 1);
        assert_eq!(h.add(job("Mat 2 of 2")), 2);
        for i in 0..MAX_JOBS {
            h.add(job(&format!("Tile {i}")));
        }
        assert_eq!(h.jobs.len(), MAX_JOBS);
        assert_eq!(h.jobs.first().map(|j| j.what.as_str()), Some("Tile 0"), "the two oldest went");
        assert_eq!(h.jobs.last().map(|j| j.id), Some(MAX_JOBS as u64 + 2));
        let long = "x".repeat(MAX_NOTE + 50);
        let id = h.add(Job { note: long, ..job("Sheet 1") });
        assert_eq!(h.get_mut(id).map(|j| j.note.chars().count()), Some(MAX_NOTE));
    }

    #[test]
    fn a_job_saves_with_its_settings_and_reads_back() {
        let mut h = History::default();
        let blade = CutSettings { force: 8, depth: 1, speed: 8, passes: 1, ..CutSettings::default() };
        let stages = crate::design::cut::stages(
            vec![(
                crate::design::cut::Step::Cut,
                vec![crate::design::cut::Piece {
                    poly: crate::design::geom::Poly::open(vec![(0.0, 0.0), (10.0, 0.0)]),
                    shape: 1,
                    op: crate::design::Op::Cut,
                }],
            )],
            &blade,
        )
        .unwrap();
        let steps = steps(&stages);
        assert_eq!(steps[0].text(), "AutoBlade in holder 1: depth 1, force 8, speed 8, 1 pass");
        h.add(Job {
            file: Some(PathBuf::from("/home/player/Designs/Birthday.mcdesign")),
            material: Some(Named { id: "vinyl".into(), name: "Adhesive vinyl".into() }),
            steps,
            blade: Some(blade),
            ended: Ended::Stopped,
            note: "Too shallow, try depth 2".into(),
            ..job("Mat 1 of 2")
        });
        let text = h.to_text().unwrap();
        assert!(text.starts_with(r#"{"format":1,"format_minor":0,"jobs":[{"id":1,"kind":"cut","at":1796000000,"took":252,"#), "{text}");
        assert!(text.contains(r#""ended":"stopped""#) && text.contains(r#""tool":"blade""#), "{text}");
        assert_eq!(History::from_text(&text).unwrap(), h);
        // A print has no tools, and leaves out what it hasn't.
        let mut p = History::default();
        p.add(Job { kind: JobKind::Print, paper: Some("Matte card stock".into()), took: 3, ..job("Sheets 1–3") });
        let text = p.to_text().unwrap();
        assert!(!text.contains("steps") && !text.contains("blade") && !text.contains("note") && !text.contains("file"), "{text}");
        // A newer major version isn't read; a file that isn't one is unreadable.
        assert!(matches!(History::from_text(r#"{"format": 2, "jobs": []}"#), Err(Problem::Newer(_))));
        assert!(History::from_text("[]").is_err());
    }

    #[test]
    fn the_history_exports_as_csv() {
        let mut h = History::default();
        h.add(Job {
            material: Some(Named { id: "card-stock".into(), name: "Card stock (65–80 lb)".into() }),
            steps: vec![Step { doing: "Cutting".into(), tool: ToolKind::Blade, holder: 1, force: 30, speed: 10, depth: Some(7), passes: 2 }],
            note: "Clean, but \"fuzzy\" corners, try force 32".into(),
            ..job("Mat 1 of 2")
        });
        let csv = h.csv();
        let mut lines = csv.lines();
        assert_eq!(lines.next(), Some("Date,Time,Kind,Project,File,What,Material,Paper,Tools,Took (s),Ended,Problem,Note"));
        let row = lines.next().unwrap();
        let (date, time) = local_date_time(1_796_000_000);
        assert!(row.starts_with(&format!("{date},{time},Cut,Birthday card,,Mat 1 of 2,Card stock (65–80 lb),,")), "{row}");
        assert!(
            row.ends_with(r#","Cutting: AutoBlade in holder 1: depth 7, force 30, speed 10, 2 passes",252,Finished,,"Clean, but ""fuzzy"" corners, try force 32""#),
            "{row}"
        );
    }

    #[test]
    fn times_read_plainly() {
        assert_eq!(
            (took_text(45), took_text(120), took_text(252), took_text(3900)),
            ("45 s".into(), "2 min".into(), "4 min 12 s".into(), "1 h 5 min".into())
        );
        assert!(when_text(1_796_000_000).contains("2026"));
    }
}
