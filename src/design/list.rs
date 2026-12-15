//! A copy of the selection for each line of a list: a name on each place card, a label for
//! each jar. Each line fills in the words of the selection's text, and the copies are set
//! out in rows on the material, each one grouped.
//!
//! How a line fills in the words:
//! - With `{1}`, `{2}` and so on in the words, each is the line's first, second… part, the
//!   parts split at tabs, or else at commas (a part in double quotes can have commas in it).
//!   `{name}` is the part under the heading "name" in the list's first line, which is then
//!   the headings and makes no copy. A text with none of these in it stays as it is.
//! - Otherwise, with one text, the whole line takes the place of its words.
//! - Otherwise the line's parts fill the texts in turn, top to bottom and left to right.
//!
//! A text left with no words is left out of that copy, and blank lines are skipped.

use serde::{Deserialize, Serialize};

use super::geom::{self, Affine, Bounds, Point};
use super::text::{Laid, Text, TextAlign};
use super::{Design, Kind, MIN_SIZE_MM, Shape};
use crate::cutter::gpgl::Mat;

/// The most copies made at once.
pub const MOST: usize = 500;

/// How the copies are made.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The room between the copies, and between them and the edge of the material, in
    /// millimetres.
    pub gap: f64,
    /// Words that run past the shape they're on are made smaller to fit.
    pub shrink: bool,
    /// When there are more copies than fit: make the roll longer, or, with a mat for each
    /// colour, put the rest on more mats, rather than leave the last lines out.
    pub more_room: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { gap: 5.0, shrink: false, more_room: true }
    }
}

/// How a line fills in the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// One text: the whole line takes the place of its words.
    Whole,
    /// Several texts: the line's parts fill them in turn.
    InTurn,
    /// `{1}` and `{name}` in the words; with names, the list's first line is the headings.
    Named { headings: bool },
}

impl Rule {
    /// The rule, as the box says it.
    pub fn about(self) -> &'static str {
        match self {
            Rule::Whole => {
                "Each line takes the place of the text's words. To fill in several texts, or part of one, put {1}, {2} and so on in the words for the line's parts, split at tabs or commas."
            }
            Rule::InTurn => {
                "Each line is split into parts at tabs, or else at commas, and the parts fill in the texts in turn, top to bottom and left to right."
            }
            Rule::Named { headings: false } => {
                "{1}, {2} and so on in the words are filled in with the line's first, second and later parts, split at tabs, or else at commas."
            }
            Rule::Named { headings: true } => {
                "Each {name} in the words is filled in with the part of the line under that heading in the list's first line, which makes no copy. Parts are split at tabs, or else at commas."
            }
        }
    }
}

/// The copies, made.
#[derive(Clone, Debug)]
pub struct Made {
    /// The design with the copies in place of the selection.
    pub design: Design,
    /// Each copy's shapes, in the order of the lines.
    pub copies: Vec<Vec<u64>>,
    /// How many lines there are to make copies of (not counting the headings).
    pub lines: usize,
    /// How many copies fit on the material as it is.
    pub fit: usize,
    /// How many copies go side by side.
    pub across: usize,
    /// The lines (counted from 1, as they are in the list) whose words run past the shape
    /// they're on: made smaller to fit, with [`Settings::shrink`].
    pub overflowing: Vec<usize>,
    /// The roll, made longer to fit them all: its new length.
    pub longer: Option<f64>,
    /// How many copies are past the material, for the Cut step to put on more mats.
    pub on_more_mats: usize,
    /// The words of the first copy's texts.
    pub first: Vec<String>,
}

/// The lines of the list that aren't blank, each with its number (from 1).
pub fn lines(list: &str) -> Vec<(usize, &str)> {
    list.trim_start_matches('\u{feff}').lines().enumerate().map(|(i, l)| (i + 1, l.trim())).filter(|(_, l)| !l.is_empty()).collect()
}

/// A line's parts: split at tabs if it has any, or else at commas. A part in double quotes
/// can have the other in it, and two double quotes in one stand for one.
pub fn parts(line: &str) -> Vec<String> {
    let sep = if line.contains('\t') { '\t' } else { ',' };
    let mut out = Vec::new();
    let mut part = String::new();
    let (mut quoted, mut was_quoted) = (false, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    part.push('"');
                } else {
                    quoted = false;
                }
            } else {
                part.push(c);
            }
        } else if c == sep {
            out.push(finish(&part, was_quoted));
            part.clear();
            was_quoted = false;
        } else if c == '"' && part.trim().is_empty() && !was_quoted {
            part.clear();
            (quoted, was_quoted) = (true, true);
        } else {
            part.push(c);
        }
    }
    out.push(finish(&part, was_quoted));
    out
}

fn finish(part: &str, quoted: bool) -> String {
    if quoted { part.trim_end().to_owned() } else { part.trim().to_owned() }
}

/// What can go between braces: a number from 1, or a heading's name.
fn is_key(key: &str) -> bool {
    !key.trim().is_empty() && key.chars().count() <= 40 && !key.contains(['{', '}', '\n'])
}

/// The names and numbers between braces in the words.
fn keys(words: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = words;
    while let Some(open) = rest.find('{') {
        let after = rest.get(open + 1..).unwrap_or("");
        match after.find('}') {
            Some(close) if is_key(after.get(..close).unwrap_or("")) => {
                out.push(after.get(..close).unwrap_or("").trim());
                rest = after.get(close + 1..).unwrap_or("");
            }
            _ => rest = after,
        }
    }
    out
}

fn is_number(key: &str) -> bool {
    key.parse::<usize>().is_ok_and(|n| n >= 1)
}

/// The words with each `{1}` and `{name}` filled in from the line's parts. A number past the
/// line's parts is left empty; a name with no heading stays as it is, to be seen.
fn fill_in(words: &str, parts: &[String], headings: &[String]) -> String {
    let mut out = String::new();
    let mut rest = words;
    while let Some(open) = rest.find('{') {
        out.push_str(rest.get(..open).unwrap_or(""));
        let after = rest.get(open + 1..).unwrap_or("");
        let Some(close) = after.find('}').filter(|&c| is_key(after.get(..c).unwrap_or(""))) else {
            out.push('{');
            rest = after;
            continue;
        };
        let raw = after.get(..close).unwrap_or("");
        let key = raw.trim();
        let part = match key.parse::<usize>() {
            Ok(n) if n >= 1 => Some(parts.get(n - 1).map_or("", String::as_str)),
            _ => headings.iter().position(|h| h.eq_ignore_ascii_case(key)).map(|i| parts.get(i).map_or("", String::as_str)),
        };
        match part {
            Some(p) => out.push_str(p),
            None => {
                out.push('{');
                out.push_str(raw);
                out.push('}');
            }
        }
        rest = after.get(close + 1..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// The selection's texts, top to bottom and left to right.
fn texts(design: &Design, ids: &[u64]) -> Vec<(u64, Text, Bounds)> {
    let mut out: Vec<(u64, Text, Bounds)> = design
        .shapes
        .iter()
        .filter(|s| ids.contains(&s.id) && !s.hidden)
        .filter_map(|s| match &s.kind {
            Kind::Text(t) => Some((s.id, t.clone(), s.bounds()?)),
            _ => None,
        })
        .collect();
    // Tops within half a millimetre are one row.
    out.sort_by(|a, b| (a.2.y0 * 2.0).round().total_cmp(&(b.2.y0 * 2.0).round()).then(a.2.x0.total_cmp(&b.2.x0)));
    out
}

/// How a line fills in the selection's words; None when there's no text in it.
pub fn rule(design: &Design, ids: &[u64]) -> Option<Rule> {
    let texts = texts(design, &design.with_groups(ids));
    if texts.is_empty() {
        return None;
    }
    let keys: Vec<&str> = texts.iter().flat_map(|(_, t, _)| keys(&t.text)).collect();
    Some(if !keys.is_empty() {
        Rule::Named { headings: keys.iter().any(|k| !is_number(k)) }
    } else if texts.len() == 1 {
        Rule::Whole
    } else {
        Rule::InTurn
    })
}

/// Where a text's lines are lined up from, on the shape: where the first line's baseline
/// starts, ends or has its middle, as it's lined up (its middle when it's curved). None along
/// a path, where the path stays put instead.
fn anchor(t: &Text, laid: &Laid) -> Option<Point> {
    if t.path.is_some() {
        return None;
    }
    let x = if t.curve.abs() > 0.01 {
        laid.advance / 2.0
    } else {
        match t.align {
            TextAlign::Left => 0.0,
            TextAlign::Centre => laid.advance / 2.0,
            TextAlign::Right => laid.advance,
        }
    };
    Some((x + laid.offset.0, laid.offset.1))
}

/// Put new words in a text, `scale` times the size, keeping its lines on the same baseline
/// and lined up on the same edge or middle, so every copy's words sit alike.
fn refill(d: &mut Design, id: u64, words: &str, scale: f64) {
    let Some(s) = d.get(id) else { return };
    let Kind::Text(old) = &s.kind else { return };
    let before = anchor(old, &old.laid());
    let (x, y) = (s.x, s.y);
    let size = (old.size * scale).max(MIN_SIZE_MM);
    let new = Text { text: words.to_owned(), size, letter: old.letter * size / old.size.max(1e-9), ..old.clone() };
    d.set_text(id, new);
    let Some(s) = d.get_mut(id) else { return };
    let Kind::Text(t) = &s.kind else { return };
    if let (Some(b), Some(a)) = (before, anchor(t, &t.laid())) {
        let (mx, my) = Affine::scale(s.sx, s.sy).then(&Affine::rotate(s.rotation)).apply((b.0 - a.0, b.1 - a.1));
        (s.x, s.y) = (x + mx, y + my);
    }
}

/// The room a text has: inside the smallest other shape it's on, keeping the smaller of the
/// margins it had each way. None for a text on no shape, which can't run past one.
fn room(template: &[Shape], text: u64, b: &Bounds) -> Option<Bounds> {
    let on = template
        .iter()
        .filter(|s| s.id != text && !s.hidden && !matches!(s.kind, Kind::Text(_)))
        .filter_map(Shape::bounds)
        .filter(|c| c.expand(1e-6).contains_bounds(b))
        .min_by(|a, c| (a.w() * a.h()).total_cmp(&(c.w() * c.h())))?;
    let mx = (b.x0 - on.x0).min(on.x1 - b.x1);
    let my = (b.y0 - on.y0).min(on.y1 - b.y1);
    Some(Bounds::new(on.x0 + mx, on.y0 + my, on.x1 - mx, on.y1 - my))
}

/// One copy, filled in from a line, where the selection is: its shapes, whether its words run
/// past their shapes, and its texts' words.
fn copy(template: &[Shape], texts: &[(u64, Text, Bounds)], words: &[Option<String>], shrink: bool) -> (Vec<Shape>, bool, Vec<String>) {
    let mut d = Design { shapes: template.to_vec(), ..Design::default() };
    let mut over = false;
    let mut said = Vec::new();
    for ((id, t, b), w) in texts.iter().zip(words) {
        let Some(w) = w.as_ref().filter(|w| !w.trim().is_empty()) else {
            d.delete(&[*id]);
            continue;
        };
        said.push(w.clone());
        if *w != t.text {
            refill(&mut d, *id, w, 1.0);
        }
        let (Some(room), Some(nb)) = (room(template, *id, b), d.get(*id).and_then(Shape::bounds)) else { continue };
        if room.expand(0.01).contains_bounds(&nb) {
            continue;
        }
        over = true;
        if !shrink || nb.w() < 1e-9 || nb.h() < 1e-9 {
            continue;
        }
        let f = (room.w() / nb.w()).min(room.h() / nb.h()).min(1.0) * 0.999;
        refill(&mut d, *id, w, f);
        // Inside the room, if it's still a little out.
        if let Some(nb) = d.get(*id).and_then(Shape::bounds) {
            let into = |lo: f64, hi: f64, r0: f64, r1: f64| {
                if lo < r0 {
                    r0 - lo
                } else if hi > r1 {
                    (r1 - hi).max(r0 - lo)
                } else {
                    0.0
                }
            };
            d.move_by(&[*id], into(nb.x0, nb.x1, room.x0, room.x1), into(nb.y0, nb.y1, room.y0, room.y1));
        }
    }
    (d.shapes, over, said)
}

/// Make a copy of the selection (and what's grouped with it) for each line of the list, the
/// copies in rows from the top-left corner of the material, in place of the selection and
/// around any other shapes. None when there's no text in the selection.
pub fn make(design: &Design, sel: &[u64], list: &str, s: &Settings) -> Option<Made> {
    let ids = design.with_groups(sel);
    let rule = rule(design, &ids)?;
    let template: Vec<Shape> = design.shapes.iter().filter(|s| ids.contains(&s.id)).cloned().collect();
    let texts = texts(design, &ids);
    let mut rows = lines(list);
    let headings: Vec<String> = match rule {
        Rule::Named { headings: true } if !rows.is_empty() => parts(rows.remove(0).1),
        _ => Vec::new(),
    };
    let lines = rows.len();
    // Each line's copy, where the selection is.
    let mut copies: Vec<(usize, Vec<Shape>, bool, Vec<String>)> = Vec::new();
    for (n, line) in rows.into_iter().take(MOST) {
        let words: Vec<Option<String>> = match rule {
            Rule::Whole => vec![Some(line.to_owned())],
            Rule::InTurn => {
                let parts = parts(line);
                (0..texts.len()).map(|i| parts.get(i).cloned()).collect()
            }
            Rule::Named { .. } => {
                let parts = parts(line);
                texts.iter().map(|(_, t, _)| Some(fill_in(&t.text, &parts, &headings))).collect()
            }
        };
        let (shapes, over, said) = copy(&template, &texts, &words, s.shrink);
        if shapes.iter().any(|s| !s.hidden && s.bounds().is_some()) {
            copies.push((n, shapes, over, said));
        }
    }
    let first = copies.first().map(|c| c.3.clone()).unwrap_or_default();
    // Each copy goes in a cell big enough for any of them.
    let cell = geom::union_all(copies.iter().flat_map(|(_, shapes, ..)| shapes.iter().filter(|s| !s.hidden).filter_map(Shape::bounds)));
    let mut out = design.clone();
    out.delete(&ids);
    let others: Vec<Bounds> = out.shapes.iter().filter(|s| !s.hidden).filter_map(Shape::bounds).collect();
    let (mw, mh) = (out.material.w, out.material.h);
    let gap = s.gap.max(0.0);
    let (w, h) = cell.map_or((0.0, 0.0), |c| (c.w(), c.h()));
    let across = if w > 0.0 && h + gap > 1e-6 && gap + w <= mw - gap + 1e-6 { ((mw - gap) / (w + gap) + 1e-9).floor().max(1.0) as usize } else { 0 };
    let (roll, split) = (out.mat == Mat::None, super::mats::split(&out));
    let x_of = |col: usize| gap + col as f64 * (w + gap);
    let y_of = |row: usize| gap + row as f64 * (h + gap);
    let free = |x: f64, y: f64| !others.iter().any(|o| o.intersects(&Bounds::new(x, y, x + w, y + h).expand(-1e-6)));
    let on_material = |y: f64| y + h <= mh - gap + 1e-6;
    // How many fit on the material, clear of the other shapes.
    let mut fit = 0;
    let mut row = 0;
    while across > 0 && on_material(y_of(row)) {
        fit += (0..across).filter(|&col| free(x_of(col), y_of(row))).count();
        row += 1;
    }
    // How far down the copies can go: the material, the longest roll, or on and on.
    let bottom = match (s.more_room, roll, split) {
        (true, true, _) => super::mats::roll_limits().1.max(mh),
        (true, false, true) => f64::INFINITY,
        _ => mh,
    };
    let mut cells: Vec<Point> = Vec::new();
    let mut row = 0;
    // Past the other shapes every cell is free, so the rows come to an end.
    while across > 0 && cells.len() < copies.len() && y_of(row) + h <= bottom - gap + 1e-6 && row < 100_000 {
        let y = y_of(row);
        cells.extend((0..across).map(x_of).filter(|&x| free(x, y)).map(|x| (x, y)).take(copies.len() - cells.len()));
        row += 1;
    }
    let mut made = Vec::new();
    let mut overflowing = Vec::new();
    let mut lowest: f64 = 0.0;
    for ((n, shapes, over, _), at) in copies.into_iter().zip(&cells) {
        let Some(c) = cell else { break };
        let ids = out.paste(shapes, 0.0);
        out.move_by(&ids, at.0 - c.x0, at.1 - c.y0);
        out.group(&ids);
        if over {
            overflowing.push(n);
        }
        lowest = lowest.max(at.1 + h);
        made.push(ids);
    }
    let mut longer = None;
    if roll && lowest + gap > mh + 1e-6 {
        let len = (lowest + gap).ceil().min(super::mats::roll_limits().1.max(mh));
        out.material.h = len;
        longer = Some(len);
    }
    let on_more_mats = if split && !roll { cells.iter().take(made.len()).filter(|c| !on_material(c.1)).count() } else { 0 };
    Some(Made { design: out, copies: made, lines, fit, across, overflowing, longer, on_more_mats, first })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An 80 by 30 mm tag with the words in the middle of it, centred. Returns its ids.
    fn tag(d: &mut Design, words: &str, at: Point) -> Vec<u64> {
        let r = d.add(Shape::new(Kind::Rect { w: 80.0, h: 30.0, corner: 0.0 }, at));
        let t = d.add(Shape::new(Kind::Text(Text { size: 8.0, align: TextAlign::Centre, ..Text::new(words) }), at));
        vec![r, t]
    }

    /// The words of a copy's texts, top to bottom.
    fn words(d: &Design, copy: &[u64]) -> Vec<String> {
        texts(d, copy).into_iter().map(|(_, t, _)| t.text).collect()
    }

    fn text_box(d: &Design, copy: &[u64]) -> Bounds {
        texts(d, copy).first().map(|t| t.2).unwrap()
    }

    #[test]
    fn a_line_is_split_at_tabs_or_else_commas() {
        assert_eq!(parts("Alice, Smith"), ["Alice", "Smith"]);
        assert_eq!(parts("Alice\tSmith, Jr."), ["Alice", "Smith, Jr."]);
        assert_eq!(parts("\"Smith, Jr.\", Bob"), ["Smith, Jr.", "Bob"]);
        assert_eq!(parts("\"He said \"\"hi\"\"\",x"), ["He said \"hi\"", "x"]);
        assert_eq!(parts("one"), ["one"]);
        assert_eq!(parts("a,,c"), ["a", "", "c"]);
        let list = "\u{feff}Alice\r\n\n  \nBob  \n";
        assert_eq!(lines(list), [(1, "Alice"), (4, "Bob")]);
    }

    #[test]
    fn braces_are_filled_in_by_number_or_heading() {
        let parts = ["Alice".to_owned(), "Smith".to_owned()];
        let headings = ["First".to_owned(), "Last".to_owned()];
        assert_eq!(fill_in("{2}, {1}", &parts, &[]), "Smith, Alice");
        assert_eq!(fill_in("{first} { last }!", &parts, &headings), "Alice Smith!");
        // Past the line's parts, nothing; a heading there isn't, as it's written.
        assert_eq!(fill_in("{1}{3}", &parts, &[]), "Alice");
        assert_eq!(fill_in("{age} {", &parts, &headings), "{age} {");
        assert_eq!(fill_in("{}{{1}}", &parts, &[]), "{}{Alice}");
        assert_eq!(keys("Dear {1} {name}, {}"), ["1", "name"]);
    }

    #[test]
    fn one_copy_for_each_line_each_grouped_in_place_of_the_selection() {
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (100.0, 100.0));
        assert_eq!(rule(&d, &ids), Some(Rule::Whole));
        d.group(&ids);
        // The text, and what it's grouped with.
        let made = make(&d, &ids[1..], "Alice\nBob\n\nCharlie, the third", &Settings::default()).unwrap();
        assert_eq!((made.lines, made.copies.len()), (3, 3));
        assert_eq!(made.first, ["Alice"]);
        let out = &made.design;
        // The tag's gone; its copies are all there is.
        assert_eq!(out.shapes.len(), 6);
        assert!(ids.iter().all(|id| out.get(*id).is_none()));
        let said: Vec<Vec<String>> = made.copies.iter().map(|c| words(out, c)).collect();
        assert_eq!(said, [["Alice"], ["Bob"], ["Charlie, the third"]]);
        let groups: Vec<Option<u64>> = made.copies.iter().map(|c| out.get(c[0]).unwrap().group).collect();
        for (c, g) in made.copies.iter().zip(&groups) {
            assert!(g.is_some());
            assert!(c.iter().all(|id| out.get(*id).unwrap().group == *g));
            assert_eq!(out.with_groups(&c[..1]).len(), 2);
        }
        assert!(groups.first() != groups.get(1));
        // Each text is named for its words.
        assert!(out.shapes.iter().any(|s| s.name == "Charlie, the third"));
    }

    #[test]
    fn several_texts_are_filled_in_turn_top_to_bottom() {
        let mut d = Design::default();
        let mut ids = tag(&mut d, "First", (100.0, 100.0));
        let t = Text { size: 6.0, align: TextAlign::Centre, ..Text::new("Second") };
        ids.push(d.add(Shape::new(Kind::Text(t), (100.0, 108.0))));
        assert_eq!(rule(&d, &ids), Some(Rule::InTurn));
        let made = make(&d, &ids, "Alice, Table 4\nBob", &Settings::default()).unwrap();
        let out = &made.design;
        assert_eq!(words(out, &made.copies[0]), ["Alice", "Table 4"]);
        // Nothing for the second text: it's left out of that copy.
        assert_eq!(words(out, &made.copies[1]), ["Bob"]);
        assert_eq!(made.copies[1].len(), 2);
    }

    #[test]
    fn braces_fill_in_from_the_line_with_headings_from_the_first() {
        let mut d = Design::default();
        let mut ids = tag(&mut d, "{first} {last}", (100.0, 100.0));
        let t = Text { size: 6.0, ..Text::new("Table {table}") };
        ids.push(d.add(Shape::new(Kind::Text(t), (100.0, 108.0))));
        let t = Text { size: 4.0, ..Text::new("Welcome") };
        ids.push(d.add(Shape::new(Kind::Text(t), (100.0, 92.0))));
        assert_eq!(rule(&d, &ids), Some(Rule::Named { headings: true }));
        let made = make(&d, &ids, "First,Last,Table\nAlice,Smith,4\nBob,Jones,7", &Settings::default()).unwrap();
        assert_eq!(made.lines, 2, "the headings make no copy");
        let out = &made.design;
        assert_eq!(words(out, &made.copies[0]), ["Welcome", "Alice Smith", "Table 4"]);
        assert_eq!(words(out, &made.copies[1]), ["Welcome", "Bob Jones", "Table 7"]);
        // Numbers, with no headings.
        let mut d = Design::default();
        let ids = tag(&mut d, "{2}, {1}", (100.0, 100.0));
        assert_eq!(rule(&d, &ids), Some(Rule::Named { headings: false }));
        let made = make(&d, &ids, "Alice\tSmith", &Settings::default()).unwrap();
        assert_eq!(words(&made.design, &made.copies[0]), ["Smith, Alice"]);
        assert!(rule(&d, &ids[..1]).is_none(), "no text in it");
        assert!(make(&d, &ids[..1], "Alice", &Settings::default()).is_none());
    }

    #[test]
    fn copies_go_in_rows_from_the_corner_of_the_material() {
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (200.0, 200.0));
        let made = make(&d, &ids, "A\nB\nC\nD", &Settings::default()).unwrap();
        let out = &made.design;
        // 85 mm a copy and its gap: three across a 12-inch mat, the fourth below.
        assert_eq!(made.across, 3);
        let corners: Vec<(f64, f64)> = made.copies.iter().map(|c| out.bounds(c).map(|b| (b.x0, b.y0)).unwrap()).collect();
        let expect = [(5.0, 5.0), (90.0, 5.0), (175.0, 5.0), (5.0, 40.0)];
        for (c, e) in corners.iter().zip(expect) {
            assert!((c.0 - e.0).abs() < 1e-6 && (c.1 - e.1).abs() < 1e-6, "{corners:?}");
        }
        // A wider gap spreads them out.
        let made = make(&d, &ids, "A\nB", &Settings { gap: 20.0, ..Settings::default() }).unwrap();
        let b = made.design.bounds(&made.copies[1]).unwrap();
        assert!((b.x0 - 120.0).abs() < 1e-6 && (b.y0 - 20.0).abs() < 1e-6, "{b:?}");
        // Around the other shapes.
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (200.0, 200.0));
        let other = d.add(Shape::new(Kind::Rect { w: 100.0, h: 100.0, corner: 0.0 }, (50.0, 50.0)));
        let made = make(&d, &ids, "A\nB\nC", &Settings::default()).unwrap();
        let o = made.design.get(other).and_then(Shape::bounds).unwrap();
        for c in &made.copies {
            assert!(!made.design.bounds(c).unwrap().intersects(&o.expand(-1e-6)));
        }
        // Eight rows down a 12-inch mat: one to the right of the other shape in each of the
        // three rows beside it, then three in each row under it.
        assert_eq!(made.fit, 3 + 3 * 5);
    }

    #[test]
    fn every_copy_sits_on_the_same_baseline() {
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (100.0, 100.0));
        // Letters that sit flat on the baseline.
        let made = make(&d, &ids, "mini\nMINI\nHx", &Settings::default()).unwrap();
        let out = &made.design;
        let bottoms: Vec<f64> = made.copies.iter().map(|c| text_box(out, c).y1 - out.bounds(c).unwrap().y0).collect();
        assert!(bottoms.iter().all(|b| (b - bottoms[0]).abs() < 0.01), "{bottoms:?}");
        // Centred, as the words were.
        for c in &made.copies {
            let (t, b) = (text_box(out, c), out.bounds(c).unwrap());
            assert!((t.center().0 - b.center().0).abs() < 0.3, "{t:?} in {b:?}");
        }
    }

    #[test]
    fn too_many_to_fit_makes_the_roll_longer_puts_them_on_more_mats_or_leaves_them_out() {
        let list: String = (1..=30).map(|i| format!("Name {i}\n")).collect();
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (100.0, 100.0));
        // Three across and eight down on a 12 by 12 mat.
        let made = make(&d, &ids, &list, &Settings::default()).unwrap();
        assert_eq!((made.lines, made.fit, made.copies.len()), (30, 24, 24));
        assert_eq!((made.longer, made.on_more_mats), (None, 0));
        // With a mat for each colour, the rest go on below, for more mats.
        d.by_colour = true;
        let made = make(&d, &ids, &list, &Settings::default()).unwrap();
        assert_eq!((made.fit, made.copies.len(), made.on_more_mats), (24, 30, 6));
        assert_eq!(made.design.material.h, 304.8);
        let made = make(&d, &ids, &list, &Settings { more_room: false, ..Settings::default() }).unwrap();
        assert_eq!(made.copies.len(), 24);
        // From the roll, it's made long enough for ten rows.
        d.by_colour = false;
        d.set_mat(Mat::None);
        d.material.h = 304.8;
        let made = make(&d, &ids, &list, &Settings::default()).unwrap();
        assert_eq!((made.fit, made.copies.len()), (24, 30));
        assert_eq!(made.longer, Some(355.0));
        assert_eq!(made.design.material.h, 355.0);
        let made = make(&d, &ids, &list, &Settings { more_room: false, ..Settings::default() }).unwrap();
        assert_eq!((made.copies.len(), made.longer), (24, None));
        // As many as the list has, and no more.
        let long: String = (1..=MOST + 5).map(|i| format!("{i}\n")).collect();
        let made = make(&d, &ids, &long, &Settings::default()).unwrap();
        assert_eq!(made.lines, MOST + 5);
        assert!(made.copies.len() <= MOST);
    }

    #[test]
    fn words_that_run_past_their_shape_are_pointed_out_or_made_smaller() {
        let mut d = Design::default();
        let ids = tag(&mut d, "Name", (100.0, 100.0));
        let list = "Al\nBartholomew Montgomery-Smithers the Third";
        let made = make(&d, &ids, list, &Settings::default()).unwrap();
        assert_eq!(made.overflowing, [2]);
        let made = make(&d, &ids, list, &Settings { shrink: true, ..Settings::default() }).unwrap();
        assert_eq!(made.overflowing, [2]);
        let out = &made.design;
        let c = &made.copies[1];
        let rect = out.shapes.iter().find(|s| c.contains(&s.id) && matches!(s.kind, Kind::Rect { .. })).and_then(Shape::bounds).unwrap();
        let t = text_box(out, c);
        assert!(rect.contains_bounds(&t), "{t:?} in {rect:?}");
        let size = |c: &[u64]| texts(out, c).first().map(|t| t.1.size).unwrap();
        assert!(size(c) < 8.0 && size(&made.copies[0]) == 8.0);
        // On no shape, words can't run past one.
        let mut d = Design::default();
        let t = d.add(Shape::new(Kind::Text(Text::new("Name")), (100.0, 100.0)));
        assert!(make(&d, &[t], list, &Settings::default()).unwrap().overflowing.is_empty());
    }
}
