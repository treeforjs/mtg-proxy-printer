//! The hardware checklist, `docs/hardware-checklist.md`, read into the steps the setup
//! walkthrough shows one at a time, and what's been done and written down as you go.
//!
//! The document is the one source. The app reads it as it's built into the program, by its
//! headings, lists, tables and blanks (`______`), and by small markers in HTML comments,
//! which GitHub doesn't show, each on a line of its own:
//!
//! - `<!-- step: ID -->` under a heading gives the step the id its results are kept by.
//! - `<!-- figure: NAME ARGS -->` puts a figure there, one the app draws
//!   (`src/app/figures.rs`).
//! - `<!-- do: COMMAND -->` a button that does what the step says, with one of the app's
//!   commands.
//! - `<!-- run: magiccraft ARGS -->` a button that runs the command line (the app's own, or
//!   `scanimage -L`) and shows what it says, there in the step.
//! - `<!-- live: WHAT ... -->` what the app sees now: the cutter, the material, the printer.
//!
//! What's ticked, chosen and written down is saved as `hardware-checklist.json` in the app's
//! data folder (see `docs/file-format.md`), and goes out as the checklist filled in, in
//! Markdown or JSON.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fileformat::{self, Kind, Problem, Unknown};

/// The checklist as it's built into the app.
pub const TEXT: &str = include_str!("../docs/hardware-checklist.md");

/// The checklist read into its sections and steps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checklist {
    /// The document's own title.
    pub title: String,
    pub sections: Vec<Section>,
    /// Markers that couldn't be read, and steps with no id: each in a sentence.
    pub problems: Vec<String>,
}

/// A `##` part of the checklist, such as a phase. The words before the first `##` are a
/// section with no title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub title: String,
    pub steps: Vec<Step>,
}

/// One step: a `###` heading and what's under it, or a section's own words before its steps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub id: String,
    /// "1.3", or empty.
    pub number: String,
    /// The heading without its number and what's in brackets after it.
    pub title: String,
    /// What's in brackets after the heading, such as "optional" or "no printer".
    pub tag: String,
    /// A section's own words, before its steps.
    pub overview: bool,
    /// The heading's line, counted from 0.
    pub line: usize,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Para),
    List(Vec<Item>),
    Table(Table),
    Code {
        lang: String,
        text: String,
    },
    Marker {
        line: usize,
        marker: Marker,
    },
    /// What to look at when a step doesn't pass: shown folded away.
    IfNot(Vec<Block>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub kind: ParaKind,
    pub spans: Vec<Span>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParaKind {
    Plain,
    /// Starts **Passes if:**.
    Passes,
    /// Starts **If not:**.
    IfNot,
}

/// A run of text, with its Markdown (bold, italics, code), or a blank to fill in.
#[derive(Clone, Debug, PartialEq)]
pub enum Span {
    Text(String),
    Blank(Blank),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Blank {
    /// What it's kept by: the words before it.
    pub key: String,
    pub line: usize,
    /// Where it is in its line, in bytes.
    pub at: Range<usize>,
    /// It's a *Yes / No* to choose from rather than a blank, kept as `yes` or `no`.
    pub choice: bool,
}

/// An item of a list. A `- [ ]` item is something to do, numbered through the step.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub todo: Option<Todo>,
    pub spans: Vec<Span>,
    pub line: usize,
    /// What's under the item: lists, code, markers.
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Todo {
    /// What its tick is kept by: the start of its words.
    pub key: String,
    /// 1 for the step's first thing to do.
    pub number: usize,
    /// Where `[ ]` is in its line, in bytes.
    pub tick: Range<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<Cell>,
}

/// A table's cell: words, or an empty cell to fill in.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    Field(Field),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The row's first cell (or its number) and the column's heading: "Width (across the
    /// mat) / Measured".
    pub key: String,
    pub kind: FieldKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    YesNo,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    Step(String),
    Figure { name: String, args: Vec<String> },
    Do(String),
    Run(String),
    Live(Vec<String>),
}

/// What each step's notes are kept by, whether the step has a "Notes:" line or not.
pub const NOTES: &str = "Notes";

impl Checklist {
    /// The checklist built into the app.
    pub fn built_in() -> &'static Checklist {
        static LIST: std::sync::OnceLock<Checklist> = std::sync::OnceLock::new();
        LIST.get_or_init(|| parse(TEXT))
    }

    /// Every step in order, each with the section it's in.
    pub fn steps(&self) -> impl Iterator<Item = (&Section, &Step)> {
        self.sections.iter().flat_map(|s| s.steps.iter().map(move |st| (s, st)))
    }

    pub fn step(&self, id: &str) -> Option<&Step> {
        self.steps().map(|(_, s)| s).find(|s| s.id == id)
    }
}

impl Step {
    /// "1.3 Test cut on copy paper", or the title alone.
    pub fn heading(&self) -> String {
        if self.number.is_empty() { self.title.clone() } else { format!("{} {}", self.number, self.title) }
    }

    /// Whether it's optional, by what its heading says.
    pub fn optional(&self) -> bool {
        self.tag.contains("optional")
    }

    /// Every block in it, those inside lists and folds too, in order.
    pub fn all_blocks(&self) -> Vec<&Block> {
        fn walk<'a>(blocks: &'a [Block], out: &mut Vec<&'a Block>) {
            for b in blocks {
                out.push(b);
                match b {
                    Block::List(items) => items.iter().for_each(|i| walk(&i.blocks, out)),
                    Block::IfNot(inner) => walk(inner, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.blocks, &mut out);
        out
    }

    /// The things to do in it, in order.
    pub fn todos(&self) -> Vec<&Item> {
        self.all_blocks()
            .into_iter()
            .filter_map(|b| if let Block::List(items) = b { Some(items) } else { None })
            .flatten()
            .filter(|i| i.todo.is_some())
            .collect()
    }

    /// The markers in it, in order.
    pub fn markers(&self) -> Vec<&Marker> {
        self.all_blocks().into_iter().filter_map(|b| if let Block::Marker { marker, .. } = b { Some(marker) } else { None }).collect()
    }

    /// Whether it has things to do, and so a result: passed, failed or skipped.
    pub fn has_result(&self) -> bool {
        !self.todos().is_empty()
    }

    /// Whether it has a "Notes:" line of its own.
    pub fn has_notes_line(&self) -> bool {
        self.blanks().iter().any(|b| b.key == NOTES)
    }

    /// Every blank in it, in order.
    pub fn blanks(&self) -> Vec<&Blank> {
        let mut out = Vec::new();
        for b in self.all_blocks() {
            let spans: Vec<&Span> = match b {
                Block::Para(p) => p.spans.iter().collect(),
                Block::List(items) => items.iter().flat_map(|i| &i.spans).collect(),
                _ => continue,
            };
            out.extend(spans.into_iter().filter_map(|s| if let Span::Blank(b) = s { Some(b) } else { None }));
        }
        out
    }

    /// Every field of its tables, in order.
    pub fn fields(&self) -> Vec<&Field> {
        self.all_blocks()
            .into_iter()
            .filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
            .flat_map(|t| &t.rows)
            .flat_map(|r| &r.cells)
            .filter_map(|c| if let Cell::Field(f) = c { Some(f) } else { None })
            .collect()
    }
}

/// A line of the document: its number, how far in its words start (in bytes), and its words.
#[derive(Clone, Copy, Debug)]
struct Line<'a> {
    no: usize,
    col: usize,
    text: &'a str,
}

impl<'a> Line<'a> {
    fn blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn indent(&self) -> usize {
        self.text.len() - self.text.trim_start().len()
    }

    /// The line with `n` more bytes of its indent taken off (no more than it has).
    fn dedent(&self, n: usize) -> Line<'a> {
        let n = n.min(self.indent());
        Line { no: self.no, col: self.col + n, text: self.text.get(n..).unwrap_or("") }
    }
}

/// What's kept while reading a step: the keys given so far, and how many things to do.
#[derive(Default)]
struct Reading {
    keys: HashSet<String>,
    todos: usize,
    tables: usize,
    problems: Vec<String>,
}

impl Reading {
    /// `key`, or with a number after it if a step has it already.
    fn unique(&mut self, key: String) -> String {
        let mut k = key.clone();
        let mut n = 2;
        while self.keys.contains(&k) {
            k = format!("{key} ({n})");
            n += 1;
        }
        self.keys.insert(k.clone());
        k
    }
}

/// Read the checklist from its Markdown.
pub fn parse(text: &str) -> Checklist {
    let lines: Vec<Line> = text.lines().enumerate().map(|(no, text)| Line { no, col: 0, text }).collect();
    let mut list = Checklist::default();
    // The headings: (level, line index).
    let heads: Vec<(usize, usize)> = {
        let mut fenced = false;
        let mut out = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if l.text.trim_start().starts_with("```") {
                fenced = !fenced;
            }
            if fenced {
                continue;
            }
            let level = l.text.chars().take_while(|c| *c == '#').count();
            if (1..=3).contains(&level) && l.text.get(level..).is_some_and(|r| r.starts_with(' ')) {
                out.push((level, i));
            }
        }
        out
    };
    let mut section = Section::default();
    for (k, (level, at)) in heads.iter().enumerate() {
        let end = heads.get(k + 1).map_or(lines.len(), |(_, i)| *i);
        let Some(head) = lines.get(*at) else { continue };
        let title = head.text.get(level + 1..).unwrap_or("").trim().to_owned();
        if *level == 1 {
            list.title = title.clone();
        }
        if *level == 2 {
            if !section.steps.is_empty() || !section.title.is_empty() {
                list.sections.push(std::mem::take(&mut section));
            }
            section.title = title.clone();
        }
        let body = lines.get(at + 1..end).unwrap_or(&[]);
        if *level < 3 && body.iter().all(|l| l.blank() || marker_of(l.text).is_some_and(|m| matches!(m, Ok(Marker::Step(_))))) {
            // A heading with nothing under it before the next: no step of its own.
            continue;
        }
        let mut reading = Reading::default();
        let mut step = Step { line: head.no, overview: *level < 3, ..Step::default() };
        (step.number, step.title, step.tag) = split_heading(&title);
        step.blocks = blocks(body, &mut reading);
        // The id is the first marker under the heading.
        step.id = match step.blocks.first() {
            Some(Block::Marker { marker: Marker::Step(id), .. }) => id.clone(),
            _ => {
                reading.problems.push(format!("\"{title}\" has no step id under it."));
                String::new()
            }
        };
        list.problems.extend(reading.problems);
        section.steps.push(step);
    }
    if !section.steps.is_empty() || !section.title.is_empty() {
        list.sections.push(section);
    }
    list
}

/// A heading's number, its title, and what's in brackets after it: "1.11 From the roll
/// *(optional)*" is ("1.11", "From the roll", "optional").
fn split_heading(heading: &str) -> (String, String, String) {
    let (mut rest, mut tag) = (heading.trim().to_owned(), String::new());
    if let Some(open) = rest.find("*(")
        && rest.ends_with(")*")
    {
        tag = rest.get(open + 2..rest.len() - 2).unwrap_or("").to_owned();
        rest = rest.get(..open).unwrap_or("").trim().to_owned();
    }
    let first = rest.split(' ').next().unwrap_or("");
    let numbered = !first.is_empty() && first.chars().all(|c| c.is_ascii_digit() || c == '.') && first.starts_with(|c: char| c.is_ascii_digit());
    if numbered {
        let title = rest.get(first.len()..).unwrap_or("").trim().to_owned();
        (first.to_owned(), title, tag)
    } else {
        (String::new(), rest, tag)
    }
}

/// The marker on a line of its own, if it's one: `<!-- kind: value -->`.
fn marker_of(text: &str) -> Option<Result<Marker, String>> {
    let inner = text.trim().strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let Some((kind, value)) = inner.split_once(':') else { return Some(Err(format!("a comment that isn't a marker: {inner}"))) };
    let value = value.trim();
    let words: Vec<String> = value.split_whitespace().map(str::to_owned).collect();
    Some(match kind.trim() {
        "step" if !value.is_empty() => Ok(Marker::Step(value.to_owned())),
        "figure" => match words.split_first() {
            Some((name, args)) => Ok(Marker::Figure { name: name.clone(), args: args.to_vec() }),
            None => Err("a figure with no name".to_owned()),
        },
        "do" if !value.is_empty() => Ok(Marker::Do(value.to_owned())),
        "run" if !value.is_empty() => Ok(Marker::Run(value.to_owned())),
        "live" if !words.is_empty() => Ok(Marker::Live(words)),
        other => Err(format!("a marker the app doesn't know: {other}: {value}")),
    })
}

/// The list item that starts on this line, if one does: how far in it is, how far in its words
/// start, and where its `[ ]` is if it's something to do.
fn item_start(text: &str) -> Option<(usize, usize, Option<Range<usize>>)> {
    let indent = text.len() - text.trim_start().len();
    let rest = text.get(indent..)?;
    if rest.starts_with("- [ ] ") || rest.starts_with("- [x] ") || rest.starts_with("- [X] ") {
        return Some((indent, indent + 6, Some(indent + 2..indent + 5)));
    }
    if rest.starts_with("- ") {
        return Some((indent, indent + 2, None));
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && rest.get(digits..).is_some_and(|r| r.starts_with(". ")) {
        return Some((indent, indent + digits + 2, None));
    }
    None
}

/// Whether a line starts a block of its own: a marker, code, a table or a list item.
fn starts_block(text: &str) -> bool {
    let t = text.trim_start();
    marker_of(text).is_some() || t.starts_with("```") || t.starts_with('|') || item_start(text).is_some()
}

/// The blocks of `lines`, which start at the left (any indent they share taken off).
fn blocks(lines: &[Line], reading: &mut Reading) -> Vec<Block> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(l) = lines.get(i) {
        if l.blank() {
            i += 1;
            continue;
        }
        let t = l.text.trim_start();
        if let Some(m) = marker_of(l.text) {
            match m {
                Ok(marker) => out.push(Block::Marker { line: l.no, marker }),
                Err(e) => reading.problems.push(format!("Line {}: {e}.", l.no + 1)),
            }
            i += 1;
        } else if let Some(lang) = t.strip_prefix("```") {
            let fence = l.indent();
            let mut code = Vec::new();
            i += 1;
            while let Some(c) = lines.get(i) {
                i += 1;
                if c.text.trim_start().starts_with("```") {
                    break;
                }
                code.push(c.dedent(fence).text);
            }
            out.push(Block::Code { lang: lang.trim().to_owned(), text: code.join("\n") });
        } else if t.starts_with('|') {
            let start = i;
            while lines.get(i).is_some_and(|l| l.text.trim_start().starts_with('|')) {
                i += 1;
            }
            out.push(Block::Table(table(lines.get(start..i).unwrap_or(&[]), reading)));
        } else if let Some((indent, _, _)) = item_start(l.text) {
            let mut items = Vec::new();
            while let Some(l) = lines.get(i) {
                match item_start(l.text) {
                    Some((at, content, tick)) if at == indent => {
                        // The item runs on while its lines are further in, blank lines and all.
                        let mut end = i + 1;
                        while let Some(n) = lines.get(end) {
                            let further = !n.blank() && n.indent() > indent;
                            let gap =
                                n.blank() && lines.get(end + 1..).unwrap_or(&[]).iter().find(|m| !m.blank()).is_some_and(|m| m.indent() > indent);
                            if !(further || gap) {
                                break;
                            }
                            end += 1;
                        }
                        items.push(item(lines.get(i..end).unwrap_or(&[]), content, tick, reading));
                        i = end;
                    }
                    _ => break,
                }
            }
            out.push(Block::List(items));
        } else {
            let start = i;
            i += 1;
            while lines.get(i).is_some_and(|l| !l.blank() && !starts_block(l.text)) {
                i += 1;
            }
            out.push(Block::Para(para(lines.get(start..i).unwrap_or(&[]), reading)));
        }
    }
    fold_if_not(out)
}

/// An "If not:" paragraph and the plain lists right after it, folded into one.
fn fold_if_not(blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut folding: Option<Vec<Block>> = None;
    for b in blocks {
        let if_not = matches!(&b, Block::Para(p) if p.kind == ParaKind::IfNot);
        let plain_list = matches!(&b, Block::List(items) if items.iter().all(|i| i.todo.is_none()));
        if if_not {
            if let Some(f) = folding.take() {
                out.push(Block::IfNot(f));
            }
            folding = Some(vec![b]);
        } else if let (true, Some(f)) = (plain_list, folding.as_mut()) {
            f.push(b);
        } else {
            if let Some(f) = folding.take() {
                out.push(Block::IfNot(f));
            }
            out.push(b);
        }
    }
    if let Some(f) = folding {
        out.push(Block::IfNot(f));
    }
    out
}

/// A list item from its lines: the first is the item's, its words start at `content`.
fn item(lines: &[Line], content: usize, tick: Option<Range<usize>>, reading: &mut Reading) -> Item {
    let Some(first) = lines.first() else { return Item { todo: None, spans: Vec::new(), line: 0, blocks: Vec::new() } };
    let mut words = vec![Line { no: first.no, col: first.col + content, text: first.text.get(content..).unwrap_or("") }];
    let mut i = 1;
    while let Some(l) = lines.get(i) {
        if l.blank() || starts_block(l.text) {
            break;
        }
        words.push(l.dedent(usize::MAX));
        i += 1;
    }
    let spans = spans(&words, reading);
    let todo = tick.map(|tick| {
        reading.todos += 1;
        let text = plain(&spans_text(&spans));
        let short: String = text.chars().take(60).collect();
        Todo { key: reading.unique(short.trim().to_owned()), number: reading.todos, tick: first.col + tick.start..first.col + tick.end }
    });
    let rest = lines.get(i..).unwrap_or(&[]);
    let shared = rest.iter().filter(|l| !l.blank()).map(Line::indent).min().unwrap_or(0);
    let rest: Vec<Line> = rest.iter().map(|l| l.dedent(shared)).collect();
    Item { todo, spans, line: first.no, blocks: blocks(&rest, reading) }
}

fn para(lines: &[Line], reading: &mut Reading) -> Para {
    let lines: Vec<Line> = lines.iter().map(|l| l.dedent(usize::MAX)).collect();
    let spans = spans(&lines, reading);
    let start = match spans.first() {
        Some(Span::Text(t)) => t.as_str(),
        _ => "",
    };
    let kind = if start.starts_with("**Passes if:**") {
        ParaKind::Passes
    } else if start.starts_with("**If not:**") {
        ParaKind::IfNot
    } else {
        ParaKind::Plain
    };
    Para { kind, spans }
}

/// A choice in a sentence, as in "Stops between pieces: Yes / No". With a colon after it
/// ("Yes / No: ______"), it's words before a blank instead.
const YES_NO: &str = "Yes / No";

/// Where the next blank or *Yes / No* is in `text`, and whether it's a choice.
fn next_blank(text: &str) -> Option<(Range<usize>, bool)> {
    let blank = text.find("___").map(|i| (i..i + text.get(i..).map_or(0, |r| r.chars().take_while(|c| *c == '_').count()), false));
    let choice = text
        .match_indices(YES_NO)
        .map(|(i, _)| i..i + YES_NO.len())
        .find(|r| !text.get(r.end..).unwrap_or("").trim_start().starts_with(':'))
        .map(|r| (r, true));
    match (blank, choice) {
        (Some(b), Some(c)) => Some(if c.0.start < b.0.start { c } else { b }),
        (b, c) => b.or(c),
    }
}

/// The words of a paragraph's lines, joined, with each blank (three `_` or more) or *Yes / No*
/// a span of its own, kept by the words before it.
fn spans(lines: &[Line], reading: &mut Reading) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut text = String::new();
    let mut since = String::new();
    let mut blanks = 0;
    let mut last: Option<String> = None;
    for (k, l) in lines.iter().enumerate() {
        if k > 0 {
            text.push(' ');
            since.push(' ');
        }
        let line = l.text.trim_end();
        let mut at = 0;
        while let Some((found, choice)) = line.get(at..).and_then(next_blank) {
            let (start, end) = (at + found.start, at + found.end);
            let before = line.get(at..start).unwrap_or("");
            text.push_str(before);
            since.push_str(before);
            if !text.is_empty() {
                out.push(Span::Text(std::mem::take(&mut text)));
            }
            blanks += 1;
            let after = line.get(end..).unwrap_or("");
            let key = blank_key(&since, after, last.as_deref(), blanks);
            last = Some(key.clone());
            let key = reading.unique(key);
            out.push(Span::Blank(Blank { key, line: l.no, at: l.col + start..l.col + end, choice }));
            since.clear();
            at = end;
        }
        let rest = line.get(at..).unwrap_or("");
        text.push_str(rest);
        since.push_str(rest);
    }
    if !text.is_empty() {
        out.push(Span::Text(text));
    }
    out
}

/// What a blank is kept by: the last few words before it (from the end of the sentence, the
/// colon or the wider gap before them, and leaving out words in brackets at the end), or
/// failing that the words after it, or the blank before it in the same paragraph (`previous`).
fn blank_key(before: &str, after: &str, previous: Option<&str>, n: usize) -> String {
    let before = plain(before);
    let mut before = before.trim().trim_end_matches(':').trim();
    // "Smallest size it reads (try 25 and 15 mm, as far as it goes): ______"
    if before.ends_with(')')
        && let Some(open) = before.rfind('(')
        && before.get(..open).is_some_and(|b| b.chars().any(char::is_alphanumeric))
    {
        before = before.get(..open).unwrap_or("").trim();
    }
    let mut cut = 0;
    for sep in [". ", "; ", ": ", ", ", ") ", "  "] {
        if let Some(i) = before.rfind(sep) {
            cut = cut.max(i + sep.len());
        }
    }
    let label = before.get(cut..).unwrap_or("").trim();
    // Words in brackets say what the blank before them was.
    let bracketed = label.starts_with('(') && label.ends_with(')');
    if !bracketed && label.chars().any(char::is_alphanumeric) {
        return label.to_owned();
    }
    let after = plain(after);
    let next = after.split(['.', ';', '_']).next().unwrap_or("").trim().trim_matches(|c: char| !c.is_alphanumeric());
    if next.chars().any(char::is_alphanumeric) { next.to_owned() } else { previous.map_or_else(|| format!("Blank {n}"), str::to_owned) }
}

/// The text of the spans, a blank as `______` and a choice as `Yes / No`.
pub fn spans_text(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|s| match s {
            Span::Text(t) => t.as_str(),
            Span::Blank(b) if b.choice => YES_NO,
            Span::Blank(_) => "______",
        })
        .collect()
}

/// Markdown's text without its marks: bold, italics, code and links.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('[')
            && let Some(close) = r.find("](")
            && let Some(end) = r.get(close..).and_then(|x| x.find(')'))
        {
            out.push_str(r.get(..close).unwrap_or(""));
            rest = r.get(close + end + 1..).unwrap_or("");
            continue;
        }
        let mut chars = rest.chars();
        if let Some(c) = chars.next()
            && c != '*'
            && c != '`'
        {
            out.push(c);
        }
        rest = chars.as_str();
    }
    out
}

fn table(lines: &[Line], reading: &mut Reading) -> Table {
    reading.tables += 1;
    let cells = |l: &Line| -> Vec<String> {
        let t = l.text.trim();
        let t = t.strip_prefix('|').unwrap_or(t);
        let t = t.strip_suffix('|').unwrap_or(t);
        t.split('|').map(|c| c.trim().to_owned()).collect()
    };
    let header = lines.first().map(cells).unwrap_or_default();
    let body: Vec<(usize, Vec<String>)> = lines.iter().skip(1).filter(|l| !l.text.contains("---")).map(|l| (l.no, cells(l))).collect();
    let prefix = if reading.tables > 1 { format!("Table {}: ", reading.tables) } else { String::new() };
    let should = header.iter().position(|h| h == "Should be");
    // A column of numbers wherever it's filled in.
    let numeric: Vec<bool> = (0..header.len())
        .map(|c| {
            let h = header.get(c).map(String::as_str).unwrap_or("");
            let filled: Vec<&str> = body.iter().filter_map(|(_, r)| r.get(c)).map(String::as_str).filter(|v| !v.is_empty()).collect();
            ["Depth", "Force", "Speed", "Passes", "Left", "Right", "Top", "Bottom"].contains(&h)
                || (h.contains("mm") && !h.contains(" / "))
                || h.starts_with("Round ")
                || (!filled.is_empty() && c > 0 && filled.iter().all(|v| number(v).is_some()))
        })
        .collect();
    let mut rows = Vec::new();
    for (n, (line, row)) in body.iter().enumerate() {
        let label = match row.first() {
            Some(first) if !first.is_empty() => plain(first),
            _ => format!("Row {}", n + 1),
        };
        let cells = (0..header.len())
            .map(|c| {
                let v = row.get(c).cloned().unwrap_or_default();
                if !v.is_empty() {
                    return Cell::Text(v);
                }
                let h = header.get(c).map(String::as_str).unwrap_or("");
                let target = should.and_then(|s| row.get(s)).map(String::as_str).unwrap_or("");
                let kind = if h.ends_with('?') || matches!(target, "yes" | "no") {
                    FieldKind::YesNo
                } else if numeric.get(c).copied().unwrap_or(false) || number(target).is_some() {
                    FieldKind::Number
                } else {
                    FieldKind::Text
                };
                let h = plain(h);
                // A column with no heading is the row's own: "Lamp: light varied by".
                let key = if h.trim().is_empty() { format!("{prefix}{label}") } else { format!("{prefix}{label} / {}", h.trim()) };
                Cell::Field(Field { key: reading.unique(key), kind })
            })
            .collect();
        rows.push(Row { line: *line, cells });
    }
    Table { header, rows }
}

/// The number a cell starts with, such as 63.0 for "63.0 mm".
pub fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    let n: String = t.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+')).collect();
    let rest = t.get(n.len()..).unwrap_or("").trim();
    if n.is_empty() || !(rest.is_empty() || rest == "mm" || rest == "%") {
        return None;
    }
    n.parse().ok()
}

// ---- what's done ----

/// How a step went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Passed,
    Failed,
    Skipped,
}

impl Outcome {
    pub const ALL: [Outcome; 3] = [Outcome::Passed, Outcome::Failed, Outcome::Skipped];

    pub fn label(self) -> &'static str {
        match self {
            Outcome::Passed => "Passed",
            Outcome::Failed => "Failed",
            Outcome::Skipped => "Skipped",
        }
    }
}

/// What's been done in the checklist, step by step, and the step on show.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Results {
    /// The step on show last, to come back to.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub at: String,
    /// Each step's results, by its id.
    pub steps: BTreeMap<String, StepResult>,
    /// What a file saved by a newer version of the app had that this one doesn't know.
    #[serde(skip)]
    pub unknown: Unknown,
}

/// One step's results.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepResult {
    /// Passed, failed or skipped, once you've said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// The things to do that are ticked, by their keys.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub done: BTreeSet<String>,
    /// What's written in its tables and blanks, and its notes, by their keys.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// When it last changed, in seconds since 1970.
    pub changed: u64,
}

impl StepResult {
    pub fn is_empty(&self) -> bool {
        self.outcome.is_none() && self.done.is_empty() && self.values.values().all(|v| v.trim().is_empty())
    }

    pub fn value(&self, key: &str) -> &str {
        self.values.get(key).map_or("", String::as_str)
    }
}

/// The longest value kept, in characters: notes are the longest.
pub const MAX_VALUE: usize = 4000;

impl Results {
    pub fn path() -> Option<PathBuf> {
        crate::paths::data_dir().map(|d| d.join("hardware-checklist.json"))
    }

    /// The saved results: none if there are none yet, or they can't be read.
    pub fn load() -> Self {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| Self::from_text(&t).ok()).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Result<Self, Problem> {
        let (mut r, unknown) = fileformat::read::<Results>(Kind::Checklist, serde_json::from_str(text)?)?;
        r.unknown = unknown;
        Ok(r)
    }

    /// The text of its file, a line to each field.
    pub fn to_text(&self) -> Result<String, String> {
        fileformat::to_text(Kind::Checklist, self, &self.unknown, true)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("HOME isn't set.")?;
        self.save_to(&path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = self.to_text()?;
        fileformat::save(path, Kind::Checklist, text.as_bytes()).map(|_| ()).map_err(|e| format!("Couldn't save the checklist's results: {e}"))
    }

    pub fn step(&self, id: &str) -> Option<&StepResult> {
        self.steps.get(id)
    }

    /// A step's results to change, made if it has none; `now` is when, in seconds since 1970.
    pub fn step_mut(&mut self, id: &str, now: u64) -> &mut StepResult {
        let r = self.steps.entry(id.to_owned()).or_default();
        r.changed = now;
        r
    }

    /// Set what's written in a step's field or blank, or take it away when it's empty.
    pub fn set_value(&mut self, id: &str, key: &str, value: &str, now: u64) {
        let value: String = value.chars().take(MAX_VALUE).collect();
        let r = self.step_mut(id, now);
        if value.is_empty() {
            r.values.remove(key);
        } else {
            r.values.insert(key.to_owned(), value);
        }
    }

    /// How many of `steps` have a result, and how many of them could.
    pub fn progress(&self, list: &Checklist) -> (usize, usize) {
        let steps: Vec<&Step> = list.steps().map(|(_, s)| s).filter(|s| s.has_result()).collect();
        let done = steps.iter().filter(|s| self.step(&s.id).is_some_and(|r| r.outcome.is_some())).count();
        (done, steps.len())
    }
}

// ---- the checklist filled in ----

/// The checklist filled in, as Markdown in the shape of the document: what's ticked is `[x]`,
/// what's written goes in its blank or cell, each step with a result says it under its
/// heading, and `note` goes under the title. Values for fields the checklist no longer has go
/// at the end.
pub fn markdown(list: &Checklist, results: &Results, text: &str, note: &str) -> String {
    let mut edits: BTreeMap<usize, Vec<(Range<usize>, String)>> = BTreeMap::new();
    let mut rows: BTreeMap<usize, String> = BTreeMap::new();
    let mut after: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    let mut known: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (_, step) in list.steps() {
        let empty = StepResult::default();
        let r = results.step(&step.id).unwrap_or(&empty);
        let keys = known.entry(step.id.as_str()).or_default();
        let mut under = Vec::new();
        if let Some(o) = r.outcome {
            under.push(format!("**Result:** {}", o.label()));
        }
        let notes = r.value(NOTES).trim();
        keys.insert(NOTES);
        if !notes.is_empty() && !step.has_notes_line() {
            under.push(format!("Notes: {}", notes.lines().collect::<Vec<_>>().join("  \n")));
        }
        if !under.is_empty() {
            let mut lines = vec![String::new()];
            for (i, u) in under.into_iter().enumerate() {
                if i > 0 {
                    lines.push(String::new());
                }
                lines.push(u);
            }
            after.insert(step.line, lines);
        }
        for b in step.all_blocks() {
            match b {
                Block::Marker { line, .. } => {
                    dropped.insert(*line);
                }
                Block::List(items) => {
                    for i in items {
                        if let Some(t) = &i.todo
                            && r.done.contains(&t.key)
                        {
                            edits.entry(i.line).or_default().push((t.tick.clone(), "[x]".into()));
                        }
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        let mut filled = false;
                        let cells: Vec<String> = row
                            .cells
                            .iter()
                            .map(|c| match c {
                                Cell::Text(t) => t.clone(),
                                Cell::Field(f) => {
                                    keys.insert(f.key.as_str());
                                    let v = r.value(&f.key).trim();
                                    filled |= !v.is_empty();
                                    v.replace('|', "\\|").replace('\n', " ")
                                }
                            })
                            .collect();
                        if filled {
                            let cells: Vec<String> = cells.iter().map(|c| if c.is_empty() { " ".to_owned() } else { format!(" {c} ") }).collect();
                            rows.insert(row.line, format!("|{}|", cells.join("|")));
                        }
                    }
                }
                _ => {}
            }
        }
        for blank in step.blanks() {
            keys.insert(blank.key.as_str());
            let v = r.value(&blank.key).trim();
            if !v.is_empty() {
                let v = match v {
                    "yes" if blank.choice => "Yes".to_owned(),
                    "no" if blank.choice => "No".to_owned(),
                    _ => v.lines().map(str::trim).collect::<Vec<_>>().join(" "),
                };
                edits.entry(blank.line).or_default().push((blank.at.clone(), format!("**{v}**")));
            }
        }
    }
    let mut out = String::new();
    for (no, line) in text.lines().enumerate() {
        if dropped.contains(&no) {
            continue;
        }
        let mut line = rows.get(&no).cloned().unwrap_or_else(|| line.to_owned());
        if let Some(e) = edits.get(&no).filter(|_| !rows.contains_key(&no)) {
            let mut e = e.clone();
            e.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
            for (r, with) in e {
                if line.get(r.clone()).is_some() {
                    line.replace_range(r, &with);
                }
            }
        }
        out.push_str(&line);
        out.push('\n');
        if no == 0 && !note.is_empty() {
            out.push('\n');
            out.push_str(note);
            out.push('\n');
        }
        for a in after.get(&no).into_iter().flatten() {
            out.push_str(a);
            out.push('\n');
        }
    }
    // Anything kept for a field or step the checklist no longer has.
    let mut left = Vec::new();
    for (id, r) in &results.steps {
        let keys = known.get(id.as_str());
        for (k, v) in &r.values {
            if !v.trim().is_empty() && !keys.is_some_and(|ks| ks.contains(k.as_str())) {
                left.push(format!("- {id}, {k}: {}", v.trim().lines().collect::<Vec<_>>().join(" ")));
            }
        }
        if keys.is_none()
            && let Some(o) = r.outcome
        {
            left.push(format!("- {id}: {}", o.label()));
        }
    }
    if !left.is_empty() {
        out.push_str("\n## Results for steps the checklist no longer has\n\n");
        out.push_str(&left.join("\n"));
        out.push('\n');
    }
    // Blank lines run together where markers were taken out.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out
}

/// The results as JSON, step by step in the checklist's order, with each step's heading, for a
/// program to read.
pub fn json(list: &Checklist, results: &Results, app_version: &str, exported: &str) -> serde_json::Value {
    let steps: Vec<serde_json::Value> = list
        .steps()
        .map(|(section, step)| {
            let r = results.step(&step.id).cloned().unwrap_or_default();
            serde_json::json!({
                "id": step.id,
                "section": section.title,
                "number": step.number,
                "title": step.title,
                "outcome": r.outcome,
                "done": step.todos().iter().filter_map(|i| i.todo.as_ref()).filter(|t| r.done.contains(&t.key)).map(|t| t.number).collect::<Vec<_>>(),
                "values": r.values,
            })
        })
        .collect();
    serde_json::json!({ "checklist": list.title, "app_version": app_version, "exported": exported, "steps": steps })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# A checklist

<!-- step: about -->

Print it.

| Date | Notes |
| --- | --- |
| | |

## Phase 1: the cutter

<!-- step: phase-1 -->

Nothing here needs the printer.

### 1.3 Test cut *(optional)*

<!-- step: test-cut -->
<!-- figure: mat-corner -->

- [ ] Choose **Copy paper** under
      *Cut › Material*.
      <!-- do: show material -->
- [ ] Run it:

      ```sh
      magiccraft test-cut
      ```

  - a nested bullet
- [x] Firmware: ________ Tools reported: ______

**Passes if:** it drops out.

| Measure | Should be | Measured |
| --- | --- | --- |
| Width | 63.0 mm | |
| Corners match | yes | |

| Try | Depth | Clean? |
| --- | --- | --- |
| 1 | 7 | |
| Kept | | |

**If not:**

- *No cutter*: look again.

Notes: ____________

## After the runs

| What | Where |
| --- | --- |
| a | b |
";

    #[test]
    fn steps_come_from_the_headings_with_their_ids() {
        let list = parse(SAMPLE);
        assert_eq!(list.title, "A checklist");
        let ids: Vec<&str> = list.steps().map(|(_, s)| s.id.as_str()).collect();
        assert_eq!(ids, ["about", "phase-1", "test-cut", ""]);
        // The last has no id, and says so.
        assert_eq!(list.problems, ["\"After the runs\" has no step id under it."]);
        let list = parse(&SAMPLE.replace("## After the runs\n", "## After the runs\n<!-- step: after -->\n"));
        assert_eq!(list.steps().last().map(|(_, s)| s.id.as_str()), Some("after"));
        let step = list.step("test-cut").unwrap();
        assert_eq!((step.number.as_str(), step.title.as_str(), step.tag.as_str()), ("1.3", "Test cut", "optional"));
        assert!(step.optional() && step.has_result() && step.has_notes_line());
        assert!(list.step("phase-1").is_some_and(|s| s.overview && !s.has_result()));
        assert_eq!(list.sections.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["", "Phase 1: the cutter", "After the runs"]);
    }

    #[test]
    fn a_step_without_an_id_is_a_problem() {
        let list = parse("# T\n\n## Phase\n\nWords.\n");
        assert_eq!(list.problems, ["\"Phase\" has no step id under it."]);
        let list = parse("# T\n<!-- step: t -->\n\n<!-- sparkle: yes -->\n");
        assert_eq!(list.problems, ["Line 4: a marker the app doesn't know: sparkle: yes."]);
    }

    #[test]
    fn todos_markers_code_and_blanks_are_read() {
        let list = parse(SAMPLE);
        let step = list.step("test-cut").unwrap();
        let todos = step.todos();
        assert_eq!(todos.len(), 3);
        let keys: Vec<&str> = todos.iter().filter_map(|i| i.todo.as_ref()).map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["Choose Copy paper under Cut › Material.", "Run it:", "Firmware: ______ Tools reported: ______"]);
        assert_eq!(todos[0].todo.as_ref().map(|t| (t.number, t.tick.clone())), Some((1, 2..5)));
        assert_eq!(
            step.markers(),
            [&Marker::Step("test-cut".into()), &Marker::Figure { name: "mat-corner".into(), args: vec![] }, &Marker::Do("show material".into())]
        );
        // Code under an item, and a nested list.
        assert!(matches!(todos[1].blocks.first(), Some(Block::Code { lang, text }) if lang == "sh" && text == "magiccraft test-cut"));
        assert!(matches!(todos[1].blocks.get(1), Some(Block::List(l)) if l.len() == 1 && l[0].todo.is_none()));
        let blanks: Vec<&str> = step.blanks().iter().map(|b| b.key.as_str()).collect();
        assert_eq!(blanks, ["Firmware", "Tools reported", NOTES]);
        let firmware = step.blanks()[0];
        assert_eq!(SAMPLE.lines().nth(firmware.line).and_then(|l| l.get(firmware.at.clone())), Some("________"));
    }

    #[test]
    fn tables_have_fields_where_they_are_empty() {
        let list = parse(SAMPLE);
        let step = list.step("test-cut").unwrap();
        let fields: Vec<(&str, FieldKind)> = step.fields().iter().map(|f| (f.key.as_str(), f.kind)).collect();
        assert_eq!(
            fields,
            [
                ("Width / Measured", FieldKind::Number),
                ("Corners match / Measured", FieldKind::YesNo),
                ("Table 2: 1 / Clean?", FieldKind::YesNo),
                ("Table 2: Kept / Depth", FieldKind::Number),
                ("Table 2: Kept / Clean?", FieldKind::YesNo),
            ]
        );
        let about = list.step("about").unwrap();
        assert_eq!(about.fields().iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["Row 1 / Date", "Row 1 / Notes"]);
    }

    #[test]
    fn if_not_folds_its_list() {
        let list = parse(SAMPLE);
        let step = list.step("test-cut").unwrap();
        let folded = step.blocks.iter().find_map(|b| if let Block::IfNot(f) = b { Some(f) } else { None }).unwrap();
        assert_eq!(folded.len(), 2);
        assert!(matches!(&folded[0], Block::Para(p) if p.kind == ParaKind::IfNot));
        // The notes after it aren't folded.
        assert!(matches!(step.blocks.last(), Some(Block::Para(p)) if p.kind == ParaKind::Plain));
    }

    #[test]
    fn blank_keys_are_the_words_before() {
        assert_eq!(blank_key("Compare them with the tanks: Black ", "", None, 1), "Black");
        assert_eq!(blank_key(" mm. **Across** ", "", None, 2), "Across");
        assert_eq!(blank_key("Iron-on kept D / F / S / P: ", "", None, 1), "Iron-on kept D / F / S / P");
        assert_eq!(blank_key(" (said) ", " (measured).", Some("it uses"), 2), "measured");
        assert_eq!(blank_key("Smallest **Size** it reads (try 25 and 15 mm, as far as it goes): ", "", None, 1), "Smallest Size it reads");
        // Nothing of its own: the blank before it, which the step makes "Pen force / speed (2)".
        assert_eq!(blank_key(" / ", "", Some("Pen force / speed"), 2), "Pen force / speed");
        assert_eq!(blank_key(" / ", "", None, 2), "Blank 2");
        // A wider gap between two things to write down on a line.
        assert_eq!(blank_key(" min  Stops between pieces: ", "", Some("Sheet 1 over Bluetooth"), 3), "Stops between pieces");
        assert_eq!(plain("**Bold** *it* `code` [link](../x.md)"), "Bold it code link");
        assert_eq!(number("63.0 mm"), Some(63.0));
        assert_eq!(number("yes"), None);
        assert_eq!(number("16 / 5 / 1"), None);
    }

    #[test]
    fn yes_or_no_in_a_sentence_is_a_choice() {
        let text = "# T\n<!-- step: t -->\n\nTime: ____ min  Stops between pieces: Yes / No\n\n- [ ] Does it read them? Yes / No: ______\n";
        let list = parse(text);
        assert!(list.problems.is_empty(), "{:?}", list.problems);
        let step = list.step("t").unwrap();
        let blanks: Vec<(&str, bool)> = step.blanks().iter().map(|b| (b.key.as_str(), b.choice)).collect();
        assert_eq!(blanks, [("Time", false), ("Stops between pieces", true), ("Does it read them? Yes / No", false)]);
        let choice = step.blanks()[1];
        assert_eq!(text.lines().nth(choice.line).and_then(|l| l.get(choice.at.clone())), Some("Yes / No"));
        // A tick keeps its words, the choice's with them.
        let keys: Vec<&str> = step.todos().iter().filter_map(|i| i.todo.as_ref()).map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["Does it read them? Yes / No: ______"]);
        // In the Markdown, as it was chosen.
        let mut r = Results::default();
        r.set_value("t", "Stops between pieces", "no", 5);
        r.set_value("t", "Time", "12", 5);
        let md = markdown(&list, &r, text, "");
        assert!(md.contains("Time: **12** min  Stops between pieces: **No**\n"), "{md}");
        // The built-in checklist's: whether the cutter waits between pieces over Bluetooth.
        let connect = Checklist::built_in().step("connect").unwrap();
        assert!(connect.blanks().iter().any(|b| b.key == "Stops between pieces" && b.choice));
        assert!(connect.blanks().iter().any(|b| b.key == "Sheet 1 over Bluetooth" && !b.choice));
    }

    #[test]
    fn the_markdown_is_the_checklist_filled_in() {
        let list = parse(SAMPLE);
        let mut r = Results { at: "test-cut".into(), ..Results::default() };
        let s = r.step_mut("test-cut", 5);
        s.outcome = Some(Outcome::Passed);
        s.done.insert("Run it:".into());
        r.set_value("test-cut", "Firmware", "1.2.3", 5);
        r.set_value("test-cut", "Width / Measured", "63.1", 5);
        r.set_value("test-cut", "Table 2: Kept / Clean?", "yes", 5);
        r.set_value("test-cut", NOTES, "Cut clean.\nCorners good.", 5);
        r.set_value("about", "Row 1 / Date", "December 15", 5);
        r.set_value("gone", "Old", "kept", 5);
        let md = markdown(&list, &r, SAMPLE, "*Filled in on December 15.*");
        assert!(md.starts_with("# A checklist\n\n*Filled in on December 15.*\n"), "{md}");
        assert!(!md.contains("<!--"), "markers go: {md}");
        assert!(md.contains("### 1.3 Test cut *(optional)*\n\n**Result:** Passed\n"), "{md}");
        assert!(md.contains("- [ ] Choose **Copy paper** under\n"));
        assert!(md.contains("- [x] Run it:\n"));
        assert!(md.contains("- [x] Firmware: **1.2.3** Tools reported: ______\n"), "an [x] in the file stays");
        assert!(md.contains("| Width | 63.0 mm | 63.1 |\n"), "{md}");
        assert!(md.contains("| Kept | | yes |\n"), "{md}");
        assert!(md.contains("| December 15 | |\n"), "{md}");
        assert!(md.contains("Notes: **Cut clean. Corners good.**\n"), "{md}");
        assert!(md.ends_with("## Results for steps the checklist no longer has\n\n- gone, Old: kept\n"), "{md}");
        assert!(!md.contains("\n\n\n"));
        // Nothing filled in: the checklist as it was, less its markers.
        let bare = markdown(&list, &Results::default(), SAMPLE, "");
        let mut without: String = SAMPLE.lines().filter(|l| !l.trim_start().starts_with("<!--")).map(|l| format!("{l}\n")).collect();
        while without.contains("\n\n\n") {
            without = without.replace("\n\n\n", "\n\n");
        }
        assert_eq!(bare, without);
    }

    #[test]
    fn the_json_has_every_step() {
        let list = parse(SAMPLE);
        let mut r = Results::default();
        r.step_mut("test-cut", 1).outcome = Some(Outcome::Failed);
        r.step_mut("test-cut", 1).done.insert("Run it:".into());
        let j = json(&list, &r, "0.3.0", "2026-12-15");
        assert_eq!(j["steps"].as_array().map(Vec::len), Some(4));
        assert_eq!(j["steps"][2]["outcome"], "failed");
        assert_eq!(j["steps"][2]["number"], "1.3");
        assert_eq!(j["steps"][2]["done"], serde_json::json!([2]));
        assert_eq!(j["app_version"], "0.3.0");
    }

    #[test]
    fn results_save_and_read_back() {
        let mut r = Results { at: "test-cut".into(), ..Results::default() };
        let s = r.step_mut("test-cut", 1_796_000_000);
        s.outcome = Some(Outcome::Skipped);
        r.set_value("test-cut", "Width / Measured", "63.1", 1_796_000_000);
        let text = r.to_text().unwrap();
        assert!(text.starts_with("{\n  \"format\": 1,\n  \"format_minor\": 0,\n  \"at\": \"test-cut\""), "{text}");
        assert_eq!(Results::from_text(&text).unwrap(), r);
        // An empty value goes.
        r.set_value("test-cut", "Width / Measured", "", 1);
        assert!(r.step("test-cut").unwrap().values.is_empty());
        assert!(matches!(Results::from_text("{\"format\": 2}"), Err(Problem::Newer(_))));
        // Notes are kept to a length.
        r.set_value("test-cut", NOTES, &"x".repeat(MAX_VALUE + 10), 1);
        assert_eq!(r.step("test-cut").unwrap().value(NOTES).len(), MAX_VALUE);
    }

    /// The checklist the app is built with reads without a problem, and every step has an id
    /// of its own.
    #[test]
    fn the_built_in_checklist_reads() {
        let list = Checklist::built_in();
        assert!(list.problems.is_empty(), "{:#?}", list.problems);
        let mut ids = HashSet::new();
        for (_, s) in list.steps() {
            assert!(!s.id.is_empty(), "{}", s.title);
            assert!(s.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{}", s.id);
            assert!(ids.insert(s.id.as_str()), "{} twice", s.id);
        }
        assert!(list.sections.len() >= 6);
        assert!(list.step("test-cut").is_some_and(|s| s.number == "1.3"));
    }
}
