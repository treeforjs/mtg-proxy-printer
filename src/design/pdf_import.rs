//! PDF, Illustrator and EPS files into designs. A PDF page's paths come in at their true size,
//! where the page puts them: the path operators of its content (`m l c v y h re`), drawn
//! through its transforms (`cm`, `q` and `Q`) and the forms it places, each painted path a
//! shape in its fill colour, or its stroke's when it's only stroked. Illustrator files are
//! PDFs inside when they're saved with "Create PDF Compatible File" (as they are unless it's
//! unticked), and are read the same way. EPS files, and Illustrator files from before it
//! saved PDFs, are PostScript, a programming language that has to be run to find its paths:
//! Ghostscript runs it, when it's installed, and makes it a PDF.
//!
//! Pictures on the page come in as pictures to print, where they are, when they're JPEGs or
//! plain pixels. Text that isn't outlined is only letters in a font until something draws it,
//! so it has no outline to cut: Ghostscript draws it into outlines when it's installed, and
//! otherwise it's left out, and the import says so.

use std::path::Path;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use super::geom::{self, Affine, El, Point};
use super::picture::{self, Picture};
use super::{MM_PER_INCH, Shape};

/// Millimetres to a PDF point.
const PT_MM: f64 = MM_PER_INCH / 72.0;
/// The most shapes taken from one page, so a map or a page of fine print can't swamp a design.
const MAX_SHAPES: usize = 20_000;
/// How deep forms placed in forms are followed.
const MAX_DEPTH: usize = 16;
/// The most a page's content (or a picture) may take once it's unpacked.
const MAX_BYTES: usize = 256 << 20;
/// A US Letter page, for a page that doesn't say its size.
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

/// Ghostscript's command.
pub const GHOSTSCRIPT: &str = "gs";

/// What a PDF page brought in.
#[derive(Debug, Default)]
pub struct Page {
    pub shapes: Vec<Shape>,
    /// What was left out or changed on the way, to tell.
    pub notes: Vec<String>,
    /// The page's size in millimetres, as it's shown.
    pub size: (f64, f64),
    /// Pieces of text that aren't outlined, and aren't among the shapes.
    pub text: usize,
}

/// A PDF to import a page of: read once, so choosing among its pages is quick.
pub struct Pdf {
    doc: Document,
    pages: Vec<ObjectId>,
    /// The file's name, for what's said.
    name: String,
    /// The file as it was, to give Ghostscript when its text needs drawing into outlines.
    source: Vec<u8>,
    /// It was PostScript (an EPS, or an old Illustrator file), made a PDF by Ghostscript.
    converted: bool,
    /// The program that runs Ghostscript.
    ghostscript: String,
    /// The same, its text drawn into outlines by Ghostscript, once that's been needed.
    outlined: Option<Result<Box<Pdf>, GsError>>,
}

impl std::fmt::Debug for Pdf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pdf").field("pages", &self.pages.len()).field("name", &self.name).field("converted", &self.converted).finish()
    }
}

/// Whether a file is PostScript rather than PDF: `%!` at its start, or the header of an EPS
/// with a preview picture.
pub fn is_postscript(data: &[u8]) -> bool {
    data.starts_with(b"%!") || data.starts_with(&[0xC5, 0xD0, 0xD3, 0xC6])
}

/// Whether a file is a PDF: `%PDF` near its start.
pub fn is_pdf(data: &[u8]) -> bool {
    data.windows(4).take(1024).any(|w| w == b"%PDF")
}

/// The arguments that have Ghostscript read a file on its input and write it as a PDF on its
/// output, its text drawn as outlines, its pages the way up they are, and an EPS cropped to
/// its bounding box. The file goes on its input, not by its name: in a Flatpak, Ghostscript
/// runs outside the sandbox, where the file's path may not be.
pub fn ghostscript_args(eps: bool) -> Vec<String> {
    let mut a: Vec<String> =
        ["-q", "-dSAFER", "-dBATCH", "-dNOPAUSE", "-sstdout=%stderr", "-sDEVICE=pdfwrite", "-dNoOutputFonts", "-dAutoRotatePages=/None"]
            .map(String::from)
            .to_vec();
    if eps {
        a.push("-dEPSCrop".into());
    }
    a.extend(["-sOutputFile=-".into(), "-".into()]);
    a
}

/// Run `program` with `input` on its input, writing it from another thread so neither side
/// waits for the other when the output's big.
fn run_with_input(program: &str, args: &[String], input: Vec<u8>) -> std::io::Result<std::process::Output> {
    use std::io::Write as _;
    use std::process::Stdio;
    let mut child = crate::host::command(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let stdin = child.stdin.take();
    let writer = std::thread::spawn(move || {
        if let Some(mut s) = stdin {
            let _ = s.write_all(&input);
        }
    });
    let out = child.wait_with_output();
    let _ = writer.join();
    out
}

/// Why Ghostscript didn't make a PDF.
#[derive(Clone, Debug, PartialEq)]
enum GsError {
    /// It isn't installed.
    Missing,
    /// It ran, and said this (or couldn't be run, and this is why).
    Failed(String),
}

/// The file `data` made a PDF by Ghostscript (`program`), its text drawn as outlines.
fn ghostscript(program: &str, data: &[u8], eps: bool) -> Result<Vec<u8>, GsError> {
    let out = run_with_input(program, &ghostscript_args(eps), data.to_vec()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { GsError::Missing } else { GsError::Failed(format!("it couldn't be run ({e})")) }
    })?;
    if !out.status.success() || !is_pdf(&out.stdout) {
        let err = String::from_utf8_lossy(&out.stderr);
        // flatpak-spawn says so when there's no such program on the system.
        if out.stdout.is_empty() && err.contains("Failed to execute child process") {
            return Err(GsError::Missing);
        }
        let said = err.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("").trim_end_matches('.');
        return Err(GsError::Failed(if said.is_empty() { "it gave no reason".to_owned() } else { said.to_owned() }));
    }
    Ok(out.stdout)
}

impl Pdf {
    /// Read a PDF, Illustrator or EPS file. PostScript goes through Ghostscript first.
    pub fn open(path: &Path) -> Result<Pdf, String> {
        Self::open_with(path, GHOSTSCRIPT)
    }

    /// The same, with Ghostscript run as `ghostscript`.
    pub fn open_with(path: &Path, ghostscript_program: &str) -> Result<Pdf, String> {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let data = std::fs::read(path).map_err(|e| format!("Couldn't read {name}: {e}"))?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let postscript = is_postscript(&data) || (ext == "eps" && !is_pdf(&data));
        let mut pdf = if postscript {
            let what = if ext == "ai" { "an old Illustrator file, in PostScript" } else { "PostScript" };
            // Said on lines of their own, short enough for a toast.
            let bytes = ghostscript(ghostscript_program, &data, ext != "ai").map_err(|e| {
                let first = format!("{name} is {what}, which MagicCraft reads through Ghostscript.");
                match e {
                    GsError::Missing => {
                        format!("{first}\nGhostscript isn't installed: install ghostscript, or save it as PDF or SVG and import that.")
                    }
                    GsError::Failed(said) => format!("{first}\nGhostscript couldn't read it: {said}."),
                }
            })?;
            let mut pdf = Self::from_bytes(&bytes, &name)?;
            pdf.converted = true;
            pdf.source = Vec::new();
            pdf
        } else if is_pdf(&data) {
            Self::from_bytes(&data, &name)?
        } else {
            return Err(format!("{name} isn't a PDF, Illustrator or EPS file MagicCraft can read."));
        };
        pdf.ghostscript = ghostscript_program.to_owned();
        Ok(pdf)
    }

    /// A PDF from its bytes. `name` is the file's, for what's said when it can't be read.
    pub fn from_bytes(data: &[u8], name: &str) -> Result<Pdf, String> {
        let options = lopdf::LoadOptions { max_decompressed_size: Some(MAX_BYTES), ..lopdf::LoadOptions::default() };
        let doc = Document::load_mem_with_options(data, options).map_err(|e| format!("{name} can't be read as a PDF: {e}."))?;
        if doc.trailer.has(b"Encrypt") {
            return Err(format!("{name} needs a password to open. Open it in a PDF viewer and save a copy without one."));
        }
        let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
        if pages.is_empty() {
            return Err(format!("{name} has no pages."));
        }
        Ok(Pdf { doc, pages, name: name.to_owned(), source: data.to_vec(), converted: false, ghostscript: GHOSTSCRIPT.to_owned(), outlined: None })
    }

    pub fn pages(&self) -> usize {
        self.pages.len()
    }

    /// The shapes on page `number` (from 1), in millimetres from the page's top-left corner,
    /// as it reads without help: quick, for choosing a page. Text that isn't outlined is left
    /// out, and only counted (in `text`), since it may be drawn into outlines when it's
    /// imported.
    pub fn preview(&self, number: usize) -> Result<Page, String> {
        let id = self.page_id(number)?;
        let found = read_page(&self.doc, id)?;
        let text = found.text;
        Ok(Page { text, ..Found { text: 0, ..found }.into_page(None) })
    }

    /// The shapes on page `number` (from 1), in millimetres from the page's top-left corner,
    /// and what was left out. Text that isn't outlined is drawn into outlines by Ghostscript,
    /// when it's installed.
    pub fn page(&mut self, number: usize) -> Result<Page, String> {
        let id = self.page_id(number)?;
        let found = read_page(&self.doc, id)?;
        if found.text == 0 || self.converted {
            return Ok(found.into_page(None));
        }
        let pages = self.pages();
        let outlined = self.outlined.get_or_insert_with(|| {
            let bytes = ghostscript(&self.ghostscript, &self.source, false)?;
            let mut pdf = Pdf::from_bytes(&bytes, "Ghostscript's copy").map_err(GsError::Failed)?;
            (pdf.converted, pdf.source) = (true, Vec::new());
            Ok(Box::new(pdf))
        });
        match outlined {
            Ok(pdf) if pdf.pages() == pages => {
                let id = pdf.page_id(number)?;
                Ok(read_page(&pdf.doc, id)?.into_page(Some(Ok(()))))
            }
            Ok(_) => Ok(found.into_page(Some(Err(GsError::Failed("its copy had other pages".into()))))),
            Err(e) => {
                let e = e.clone();
                Ok(found.into_page(Some(Err(e))))
            }
        }
    }

    fn page_id(&self, number: usize) -> Result<ObjectId, String> {
        number.checked_sub(1).and_then(|i| self.pages.get(i)).copied().ok_or_else(|| format!("There's no page {number}: it has {}.", self.pages()))
    }
}

/// What reading a page found.
#[derive(Debug, Default)]
struct Found {
    shapes: Vec<Shape>,
    /// Pieces of text that aren't outlined.
    text: usize,
    /// Pictures that couldn't be brought in.
    pictures_left: usize,
    /// Shapes past the most taken.
    more: usize,
    size: (f64, f64),
    /// The page says it's an Illustrator file saved without its PDF content.
    no_pdf_content: bool,
}

impl Found {
    /// The page, with notes on what was left out, each short enough for a toast. `outlined`
    /// says whether text was drawn into outlines, or why it couldn't be.
    fn into_page(self, outlined: Option<Result<(), GsError>>) -> Page {
        let mut notes = Vec::new();
        let text = if matches!(outlined, Some(Ok(()))) { 0 } else { self.text };
        match outlined {
            Some(Ok(())) => notes.push("Its text came in as outlines, drawn by Ghostscript.".into()),
            Some(Err(GsError::Missing)) if text > 0 => {
                notes.push("Its text was left out: it isn't outlined, and Ghostscript isn't installed to outline it.".into());
            }
            Some(Err(GsError::Failed(_))) if text > 0 => {
                notes.push("Its text was left out: it isn't outlined, and Ghostscript couldn't outline it.".into())
            }
            _ if text > 0 => notes.push("Its text was left out: it isn't outlined.".into()),
            _ => {}
        }
        match self.pictures_left {
            0 => {}
            1 => notes.push("A picture of a kind MagicCraft can't read was left out.".into()),
            n => notes.push(format!("{n} pictures of kinds MagicCraft can't read were left out.")),
        }
        if self.more > 0 {
            notes.push(format!("Only the first {MAX_SHAPES} shapes came in: {} more were left out.", self.more));
        }
        Page { shapes: self.shapes, notes, size: self.size, text }
    }
}

/// A number from an object, whole or not.
fn num(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

/// The numbers among the operands.
fn nums(operands: &[Object]) -> Vec<f64> {
    operands.iter().filter_map(num).collect()
}

/// Follow a reference to what it names.
fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |(_, o)| o)
}

/// A key of a page, or of the pages it's in when it doesn't say itself.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut node = page;
    for _ in 0..32 {
        if let Ok(v) = node.get(key) {
            return Some(deref(doc, v));
        }
        node = node.get(b"Parent").ok().and_then(|p| deref(doc, p).as_dict().ok())?;
    }
    None
}

/// A rectangle `[x0 y0 x1 y1]`, its corners in order.
fn rect(doc: &Document, o: Option<&Object>) -> Option<[f64; 4]> {
    let a = o?.as_array().ok()?;
    let v: Vec<f64> = a.iter().filter_map(|o| num(deref(doc, o))).collect();
    let [x0, y0, x1, y1] = v.as_slice() else { return None };
    let r = [x0.min(*x1), y0.min(*y1), x0.max(*x1), y0.max(*y1)];
    (r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0).then_some(r)
}

/// How a colour is given.
#[derive(Clone, Debug, PartialEq)]
enum Space {
    Gray,
    Rgb,
    Cmyk,
    /// L*a*b*: shown by its lightness.
    Lab,
    /// A colour by its number in a table of colours in `base`.
    Indexed {
        base: Box<Space>,
        table: Vec<u8>,
    },
    /// A spot colour or the like, by how much of it: shown as `full` at full strength, over
    /// white.
    Tint {
        full: [u8; 3],
    },
    /// A pattern: the colour stays as it was.
    Pattern,
}

impl Space {
    fn components(&self) -> usize {
        match self {
            Space::Gray | Space::Indexed { .. } | Space::Tint { .. } => 1,
            Space::Rgb | Space::Lab => 3,
            Space::Cmyk => 4,
            Space::Pattern => 0,
        }
    }

    /// The colour components `c` (0–1, or an index) make, on screen.
    fn rgb(&self, c: &[f64]) -> Option<[u8; 3]> {
        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        match (self, c) {
            (Space::Gray, [g, ..]) => Some([byte(*g); 3]),
            (Space::Rgb, [r, g, b, ..]) => Some([byte(*r), byte(*g), byte(*b)]),
            (Space::Cmyk, [c, m, y, k, ..]) => Some([byte((1.0 - c) * (1.0 - k)), byte((1.0 - m) * (1.0 - k)), byte((1.0 - y) * (1.0 - k))]),
            (Space::Lab, [l, ..]) => Some([byte(l / 100.0); 3]),
            (Space::Indexed { base, table }, [i, ..]) => {
                let n = base.components();
                let at = (i.max(0.0) as usize) * n;
                let entry: Vec<f64> = table.get(at..at + n)?.iter().map(|&b| f64::from(b) / 255.0).collect();
                base.rgb(&entry)
            }
            (Space::Tint { full }, [t, ..]) => {
                let t = t.clamp(0.0, 1.0);
                Some(full.map(|f| (255.0 - (255.0 - f64::from(f)) * t).round() as u8))
            }
            _ => None,
        }
    }

    /// The colour a new colour space starts with: black, or the first in a table.
    fn initial(&self) -> Option<[u8; 3]> {
        match self {
            Space::Cmyk => self.rgb(&[0.0, 0.0, 0.0, 1.0]),
            Space::Tint { .. } => self.rgb(&[1.0]),
            Space::Pattern => None,
            _ => self.rgb(&[0.0, 0.0, 0.0]),
        }
    }
}

/// The resources a page or a form draws from, nearest first.
#[derive(Clone)]
struct Resources<'a> {
    dicts: Vec<&'a Dictionary>,
}

impl<'a> Resources<'a> {
    /// The resource named `name` of kind `kind` (`XObject`, `ColorSpace`, `Shading`).
    fn get(&self, doc: &'a Document, kind: &[u8], name: &[u8]) -> Option<&'a Object> {
        self.dicts.iter().find_map(|d| {
            let group = deref(doc, d.get(kind).ok()?).as_dict().ok()?;
            Some(deref(doc, group.get(name).ok()?))
        })
    }
}

/// A colour space from its name or its array.
fn space(doc: &Document, res: &Resources, o: &Object, depth: usize) -> Option<Space> {
    if depth > 4 {
        return None;
    }
    let o = deref(doc, o);
    match o {
        Object::Name(n) => match n.as_slice() {
            b"DeviceGray" | b"G" | b"CalGray" => Some(Space::Gray),
            b"DeviceRGB" | b"RGB" | b"CalRGB" => Some(Space::Rgb),
            b"DeviceCMYK" | b"CMYK" => Some(Space::Cmyk),
            b"Pattern" => Some(Space::Pattern),
            other => space(doc, res, res.get(doc, b"ColorSpace", other)?, depth + 1),
        },
        Object::Array(a) => {
            let kind = a.first().map(|k| deref(doc, k)).and_then(|k| k.as_name().ok())?;
            match kind {
                b"CalGray" => Some(Space::Gray),
                b"CalRGB" => Some(Space::Rgb),
                b"Lab" => Some(Space::Lab),
                b"Pattern" => Some(Space::Pattern),
                b"ICCBased" => {
                    let s = deref(doc, a.get(1)?).as_stream().ok()?;
                    match s.dict.get(b"N").ok().and_then(|n| n.as_i64().ok()) {
                        Some(1) => Some(Space::Gray),
                        Some(4) => Some(Space::Cmyk),
                        _ => Some(Space::Rgb),
                    }
                }
                b"Indexed" | b"I" => {
                    let base = space(doc, res, a.get(1)?, depth + 1)?;
                    let table = match deref(doc, a.get(3)?) {
                        Object::String(s, _) => s.clone(),
                        Object::Stream(s) => s.decompressed_content().ok()?,
                        _ => return None,
                    };
                    Some(Space::Indexed { base: Box::new(base), table })
                }
                b"Separation" | b"DeviceN" => {
                    // The colour at full strength, from the tint transform when it's the simple
                    // kind (an exponential function to an alternate space); black otherwise.
                    let alt = space(doc, res, a.get(2)?, depth + 1).unwrap_or(Space::Gray);
                    let full = a
                        .get(3)
                        .map(|f| deref(doc, f))
                        .and_then(|f| f.as_dict().ok().or_else(|| f.as_stream().ok().map(|s| &s.dict)))
                        .filter(|f| f.get(b"FunctionType").ok().and_then(num) == Some(2.0))
                        .and_then(|f| f.get(b"C1").ok())
                        .and_then(|c| c.as_array().ok())
                        .and_then(|c| alt.rgb(&c.iter().filter_map(num).collect::<Vec<_>>()))
                        .unwrap_or([0, 0, 0]);
                    Some(Space::Tint { full })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The graphics state that `q` saves and `Q` brings back.
#[derive(Clone)]
struct State {
    /// From the content's own space to millimetres on the page.
    ctm: Affine,
    fill: [u8; 3],
    stroke: [u8; 3],
    fill_space: Space,
    stroke_space: Space,
    /// The last clipping path, in millimetres: a gradient fills it.
    clip: Option<Vec<El>>,
    /// How text is drawn: 3 and 7 are invisible.
    render: i64,
}

/// Reads a page's content into shapes.
struct Reader<'a> {
    doc: &'a Document,
    found: Found,
    state: State,
    saved: Vec<State>,
    path: Vec<El>,
    /// Where the path is, and where its piece started, in millimetres.
    at: Point,
    start: Point,
    /// `W` or `W*` came: the path is a clipping path once it's painted.
    clipping: bool,
    /// Inside BT … ET, and whether any of it showed.
    text_shown: bool,
    /// Forms being drawn, so one that places itself isn't followed for ever.
    forms: Vec<ObjectId>,
}

fn read_page(doc: &Document, id: ObjectId) -> Result<Found, String> {
    let page = doc.get_dictionary(id).map_err(|e| format!("A page can't be read: {e}."))?;
    let user_unit = inherited(doc, page, b"UserUnit").and_then(num).filter(|u| *u > 0.0).unwrap_or(1.0);
    let media = rect(doc, inherited(doc, page, b"MediaBox")).unwrap_or(LETTER);
    // What's shown is the crop box, where it's inside the media box.
    let crop = rect(doc, inherited(doc, page, b"CropBox"))
        .map(|c| [c[0].max(media[0]), c[1].max(media[1]), c[2].min(media[2]), c[3].min(media[3])])
        .filter(|c| c[2] > c[0] && c[3] > c[1])
        .unwrap_or(media);
    let k = PT_MM * user_unit;
    let (w, h) = ((crop[2] - crop[0]) * k, (crop[3] - crop[1]) * k);
    // To millimetres from the top-left corner, y down, then turned as the page says.
    let to_page = Affine([k, 0.0, 0.0, -k, -crop[0] * k, crop[3] * k]);
    let rotate = inherited(doc, page, b"Rotate").and_then(num).map_or(0, |r| (r as i64).rem_euclid(360));
    let (turn, size) = match rotate {
        90 => (Affine([0.0, 1.0, -1.0, 0.0, h, 0.0]), (h, w)),
        180 => (Affine([-1.0, 0.0, 0.0, -1.0, w, h]), (w, h)),
        270 => (Affine([0.0, -1.0, 1.0, 0.0, 0.0, w]), (h, w)),
        _ => (Affine::IDENTITY, (w, h)),
    };
    let content = doc.get_page_content_with_limit(id, MAX_BYTES).map_err(|e| format!("A page is too big to read: {e}."))?;
    let ops = Content::decode(&content).map_err(|e| format!("The page's content can't be read: {e}."))?.operations;
    let (direct, referred) = doc.get_page_resources(id).unwrap_or((None, Vec::new()));
    let mut dicts: Vec<&Dictionary> = direct.into_iter().collect();
    dicts.extend(referred.into_iter().filter_map(|r| doc.get_dictionary(r).ok()));
    let state = State {
        ctm: to_page.then(&turn),
        fill: [0, 0, 0],
        stroke: [0, 0, 0],
        fill_space: Space::Gray,
        stroke_space: Space::Gray,
        clip: None,
        render: 0,
    };
    let mut r = Reader {
        doc,
        found: Found { size, ..Found::default() },
        state,
        saved: Vec::new(),
        path: Vec::new(),
        at: (0.0, 0.0),
        start: (0.0, 0.0),
        clipping: false,
        text_shown: false,
        forms: Vec::new(),
    };
    r.found.no_pdf_content = content.windows(19).any(|w| w == b"without PDF Content");
    r.run(&ops, &Resources { dicts }, 0);
    if r.found.no_pdf_content && r.found.shapes.is_empty() {
        return Err("This Illustrator file was saved without its PDF content. Open it in Illustrator and save it again with Create PDF Compatible File ticked.".into());
    }
    Ok(r.found)
}

impl Reader<'_> {
    fn run(&mut self, ops: &[Operation], res: &Resources, depth: usize) {
        for op in ops {
            let n = nums(&op.operands);
            let pt = |i: usize| -> Option<Point> { Some((*n.get(i)?, *n.get(i + 1)?)) };
            let m = self.state.ctm;
            match op.operator.as_str() {
                "q" => self.saved.push(self.state.clone()),
                "Q" => {
                    if let Some(s) = self.saved.pop() {
                        self.state = s;
                    }
                }
                "cm" => {
                    if let [a, b, c, d, e, f] = n.as_slice() {
                        self.state.ctm = Affine([*a, *b, *c, *d, *e, *f]).then(&m);
                    }
                }
                "m" => {
                    if let Some(p) = pt(0) {
                        let p = m.apply(p);
                        self.path.push(El::Move(p));
                        (self.at, self.start) = (p, p);
                    }
                }
                "l" => {
                    if let Some(p) = pt(0) {
                        self.line_to(m.apply(p));
                    }
                }
                "c" => {
                    if let (Some(c1), Some(c2), Some(p)) = (pt(0), pt(2), pt(4)) {
                        self.curve_to(m.apply(c1), m.apply(c2), m.apply(p));
                    }
                }
                "v" => {
                    if let (Some(c2), Some(p)) = (pt(0), pt(2)) {
                        self.curve_to(self.at, m.apply(c2), m.apply(p));
                    }
                }
                "y" => {
                    if let (Some(c1), Some(p)) = (pt(0), pt(2)) {
                        let p = m.apply(p);
                        self.curve_to(m.apply(c1), p, p);
                    }
                }
                "h" => self.close(),
                "re" => {
                    if let [x, y, w, h] = n.as_slice() {
                        let corners = [(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)].map(|p| m.apply(p));
                        let [a, b, c, d] = corners;
                        self.path.extend([El::Move(a), El::Line(b), El::Line(c), El::Line(d), El::Close]);
                        (self.at, self.start) = (a, a);
                    }
                }
                "S" => self.paint(false, true, false),
                "s" => self.paint(false, true, true),
                "f" | "F" | "f*" => self.paint(true, false, false),
                "B" | "B*" => self.paint(true, true, false),
                "b" | "b*" => self.paint(true, true, true),
                "n" => self.paint(false, false, false),
                "W" | "W*" => self.clipping = true,
                "g" | "G" | "rg" | "RG" | "k" | "K" => {
                    let space = match op.operator.as_str() {
                        "g" | "G" => Space::Gray,
                        "rg" | "RG" => Space::Rgb,
                        _ => Space::Cmyk,
                    };
                    let stroke = op.operator.chars().all(|c| c.is_ascii_uppercase());
                    self.set_colour(stroke, Some(space), &n);
                }
                "cs" | "CS" => {
                    let stroke = op.operator == "CS";
                    if let Some(s) = op.operands.first().and_then(|o| space(self.doc, res, o, 0)) {
                        let initial = s.initial();
                        if stroke {
                            self.state.stroke_space = s;
                        } else {
                            self.state.fill_space = s;
                        }
                        if let Some(c) = initial {
                            *self.colour_mut(stroke) = c;
                        }
                    }
                }
                "sc" | "scn" | "SC" | "SCN" => self.set_colour(op.operator.starts_with('S'), None, &n),
                "BT" => self.text_shown = false,
                "ET" => {
                    if self.text_shown {
                        self.found.text += 1;
                    }
                    self.text_shown = false;
                }
                "Tr" => self.state.render = n.first().map_or(0, |r| *r as i64),
                "Tj" | "TJ" | "'" | "\"" => {
                    if !matches!(self.state.render, 3 | 7) {
                        self.text_shown = true;
                    }
                }
                "Do" => {
                    if let Some(name) = op.operands.first().and_then(|o| o.as_name().ok()) {
                        self.place(res, name, depth);
                    }
                }
                "BI" => self.found.pictures_left += 1,
                "sh" => self.gradient(res, op.operands.first().and_then(|o| o.as_name().ok())),
                _ => {}
            }
        }
    }

    fn colour_mut(&mut self, stroke: bool) -> &mut [u8; 3] {
        if stroke { &mut self.state.stroke } else { &mut self.state.fill }
    }

    /// A colour set by `g`, `rg`, `k` (which set their space too) or `sc` and `scn`.
    fn set_colour(&mut self, stroke: bool, space: Option<Space>, n: &[f64]) {
        if let Some(s) = space {
            if stroke {
                self.state.stroke_space = s;
            } else {
                self.state.fill_space = s;
            }
        }
        let s = if stroke { &self.state.stroke_space } else { &self.state.fill_space };
        if let Some(c) = s.rgb(n) {
            *self.colour_mut(stroke) = c;
        }
    }

    fn line_to(&mut self, p: Point) {
        if self.path.is_empty() {
            self.path.push(El::Move(self.at));
        }
        self.path.push(El::Line(p));
        self.at = p;
    }

    fn curve_to(&mut self, c1: Point, c2: Point, p: Point) {
        if self.path.is_empty() {
            self.path.push(El::Move(self.at));
        }
        self.path.push(El::Cubic(c1, c2, p));
        self.at = p;
    }

    fn close(&mut self) {
        if !self.path.is_empty() && !matches!(self.path.last(), Some(El::Close)) {
            self.path.push(El::Close);
        }
        self.at = self.start;
    }

    /// The path is done: a shape when it's filled or stroked, the clip when it's clipping.
    fn paint(&mut self, fill: bool, stroke: bool, close: bool) {
        if close {
            self.close();
        }
        let path = std::mem::take(&mut self.path);
        if std::mem::take(&mut self.clipping) {
            self.state.clip = Some(path.clone());
        }
        if !(fill || stroke) {
            return;
        }
        // A filled path is closed, every piece of it.
        let d = if fill { closed(&path) } else { path };
        let colour = if fill { self.state.fill } else { self.state.stroke };
        self.add(d, colour);
    }

    fn add(&mut self, d: Vec<El>, colour: [u8; 3]) {
        if geom::flatten(&d, geom::TOLERANCE_MM).iter().all(|p| p.length() < 1e-6) {
            return;
        }
        if self.found.shapes.len() >= MAX_SHAPES {
            self.found.more += 1;
            return;
        }
        self.found.shapes.push(Shape { colour, ..Shape::from_path(&d, "Shape") });
    }

    /// A gradient (`sh`) fills the clipping path: it comes in as a shape in the gradient's
    /// first colour.
    fn gradient(&mut self, res: &Resources, name: Option<&[u8]>) {
        let Some(clip) = self.state.clip.clone() else { return };
        let colour = name
            .and_then(|n| res.get(self.doc, b"Shading", n))
            .and_then(|s| s.as_dict().ok().or_else(|| s.as_stream().ok().map(|s| &s.dict)))
            .and_then(|s| {
                let space = space(self.doc, res, s.get(b"ColorSpace").ok()?, 0)?;
                let f = deref(self.doc, s.get(b"Function").ok()?);
                let f = match f {
                    Object::Array(a) => deref(self.doc, a.first()?),
                    f => f,
                };
                let f = f.as_dict().ok().or_else(|| f.as_stream().ok().map(|s| &s.dict))?;
                let c0 = f.get(b"C0").ok().and_then(|c| c.as_array().ok()).map(|c| c.iter().filter_map(num).collect::<Vec<_>>());
                let first = f.get(b"Functions").ok().and_then(|fs| fs.as_array().ok()).and_then(|fs| fs.first()).map(|f| deref(self.doc, f));
                let c0 = c0.or_else(|| {
                    let d = first?.as_dict().ok()?;
                    Some(d.get(b"C0").ok()?.as_array().ok()?.iter().filter_map(num).collect())
                })?;
                space.rgb(&c0)
            })
            .unwrap_or(self.state.fill);
        self.add(closed(&clip), colour);
    }

    /// A form or a picture placed by `Do`.
    fn place(&mut self, res: &Resources, name: &[u8], depth: usize) {
        let Some(obj) = res.dicts.iter().find_map(|d| {
            let group = deref(self.doc, d.get(b"XObject").ok()?).as_dict().ok()?;
            group.get(name).ok()
        }) else {
            return;
        };
        let id = obj.as_reference().ok();
        let Ok(stream) = deref(self.doc, obj).as_stream() else { return };
        match stream.dict.get(b"Subtype").ok().and_then(|s| s.as_name().ok()) {
            Some(b"Form") => {
                if depth >= MAX_DEPTH || id.is_some_and(|id| self.forms.contains(&id)) {
                    return;
                }
                let Ok(content) = stream.decompressed_content_with_limit(MAX_BYTES) else { return };
                let ops = Content::decode(&content).map(|c| c.operations).unwrap_or_default();
                let mut inner = res.clone();
                if let Some(own) = stream.dict.get(b"Resources").ok().and_then(|r| deref(self.doc, r).as_dict().ok()) {
                    inner.dicts.insert(0, own);
                }
                let saved = (self.state.clone(), self.saved.len(), std::mem::take(&mut self.path));
                let matrix = stream.dict.get(b"Matrix").ok().and_then(|m| m.as_array().ok()).map(|m| nums(m));
                if let Some([a, b, c, d, e, f]) = matrix.as_deref() {
                    self.state.ctm = Affine([*a, *b, *c, *d, *e, *f]).then(&self.state.ctm);
                }
                self.forms.extend(id);
                self.run(&ops, &inner, depth + 1);
                if id.is_some() {
                    self.forms.pop();
                }
                self.saved.truncate(saved.1);
                (self.state, self.path) = (saved.0, saved.2);
            }
            Some(b"Image") => match self.picture(stream, res) {
                Some(s) if self.found.shapes.len() < MAX_SHAPES => self.found.shapes.push(s),
                Some(_) => self.found.more += 1,
                None => self.found.pictures_left += 1,
            },
            _ => {}
        }
    }

    /// A picture placed on the page, as a picture shape where it is: its pixels fill the
    /// square from (0, 0) to (1, 1) of the space it's drawn in, its first row at the top.
    fn picture(&self, s: &Stream, res: &Resources) -> Option<Shape> {
        let d = &s.dict;
        if d.get(b"ImageMask").ok().and_then(|m| m.as_bool().ok()) == Some(true) {
            return None;
        }
        let data = match s.filters().ok().as_deref() {
            Some([b"DCTDecode"]) => s.content.clone(),
            Some([.., b"DCTDecode" | b"JPXDecode" | b"JBIG2Decode" | b"CCITTFaxDecode"]) => return None,
            _ => {
                let w = d.get(b"Width").ok().and_then(num)? as u32;
                let h = d.get(b"Height").ok().and_then(num)? as u32;
                let bits = d.get(b"BitsPerComponent").ok().and_then(num).unwrap_or(8.0) as u32;
                let space = space(self.doc, res, d.get(b"ColorSpace").ok()?, 0)?;
                let raw = s.decompressed_content_with_limit(MAX_BYTES).ok()?;
                let mut img = pixels(&raw, w, h, bits, &space)?;
                if let Some(mask) = d.get(b"SMask").ok().map(|m| deref(self.doc, m)).and_then(|m| m.as_stream().ok()) {
                    soft_mask(&mut img, mask);
                }
                let mut png = Vec::new();
                img.write_with_encoder(image::codecs::png::PngEncoder::new(&mut png)).ok()?;
                png
            }
        };
        let mut p = Picture::from_bytes(data).ok()?;
        // Where its corners land: top-left, top-right and bottom-left.
        let m = self.state.ctm;
        let (tl, tr, bl) = (m.apply((0.0, 1.0)), m.apply((1.0, 1.0)), m.apply((0.0, 0.0)));
        let (across, down) = ((tr.0 - tl.0, tr.1 - tl.1), (bl.0 - tl.0, bl.1 - tl.1));
        let (w, h) = (across.0.hypot(across.1), down.0.hypot(down.1));
        if w < 1e-6 || h < 1e-6 {
            return None;
        }
        (p.w, p.h) = (w, h);
        let rotation = across.1.atan2(across.0).to_degrees().rem_euclid(360.0);
        // Flipped when going down from its top edge turns the other way from usual.
        let flipped = across.0 * down.1 - across.1 * down.0 < 0.0;
        let middle = (tl.0 + (across.0 + down.0) / 2.0, tl.1 + (across.1 + down.1) / 2.0);
        let shape = picture::shape(p, "Picture");
        Some(Shape { x: middle.0, y: middle.1, rotation, sy: if flipped { -1.0 } else { 1.0 }, ..shape })
    }
}

/// The path with every piece closed.
fn closed(path: &[El]) -> Vec<El> {
    let mut out = Vec::with_capacity(path.len() + 2);
    for el in path {
        if matches!(el, El::Move(_)) && !matches!(out.last(), None | Some(El::Close)) {
            out.push(El::Close);
        }
        out.push(*el);
    }
    if !matches!(out.last(), None | Some(El::Close)) {
        out.push(El::Close);
    }
    out
}

/// A picture's samples, `bits` to a component, as pixels.
fn pixels(raw: &[u8], w: u32, h: u32, bits: u32, space: &Space) -> Option<image::RgbaImage> {
    let comps = space.components();
    if w == 0 || h == 0 || comps == 0 || !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let row_bits = (w as usize).checked_mul(comps)?.checked_mul(bits as usize)?;
    let row = row_bits.div_ceil(8);
    if raw.len() < row.checked_mul(h as usize)? {
        return None;
    }
    let max = f64::from((1u32 << bits.min(16)) - 1);
    let indexed = matches!(space, Space::Indexed { .. });
    let sample = |y: usize, i: usize| -> f64 {
        let bit = i * bits as usize;
        let at = y * row + bit / 8;
        let v = match bits {
            16 => u32::from(raw.get(at).copied().unwrap_or(0)) << 8 | u32::from(raw.get(at + 1).copied().unwrap_or(0)),
            8 => u32::from(raw.get(at).copied().unwrap_or(0)),
            _ => {
                let byte = u32::from(raw.get(at).copied().unwrap_or(0));
                (byte >> (8 - bits - (bit % 8) as u32)) & ((1 << bits) - 1)
            }
        };
        if indexed { f64::from(v) } else { f64::from(v) / max }
    };
    let mut img = image::RgbaImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let c: Vec<f64> = (0..comps).map(|k| sample(y as usize, x as usize * comps + k)).collect();
        let [r, g, b] = space.rgb(&c).unwrap_or([0, 0, 0]);
        *p = image::Rgba([r, g, b, 255]);
    }
    Some(img)
}

/// A soft mask's 8-bit greys as the picture's see-through, when it's the picture's size.
fn soft_mask(img: &mut image::RgbaImage, mask: &Stream) {
    let d = &mask.dict;
    let size = (d.get(b"Width").ok().and_then(num), d.get(b"Height").ok().and_then(num));
    if size != (Some(f64::from(img.width())), Some(f64::from(img.height()))) || d.get(b"BitsPerComponent").ok().and_then(num).unwrap_or(8.0) != 8.0 {
        return;
    }
    let Ok(alpha) = mask.decompressed_content_with_limit(MAX_BYTES) else { return };
    for (p, a) in img.pixels_mut().zip(alpha) {
        p.0[3] = a;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::design::Kind;
    use crate::design::geom::Bounds;

    /// A test page: its media box, how it's turned, its content, its resources, and its
    /// content stream's own dictionary entries (a filter).
    pub type TestPage<'a> = ([f64; 4], i32, Vec<u8>, &'a str, &'a str);

    /// A PDF of these pages, each `(media box, rotate, content, resources)`, with `extra`
    /// objects numbered from 100 for resources to refer to.
    pub fn pdf(pages: &[([f64; 4], i32, &[u8], &str)], extra: &[Vec<u8>]) -> Vec<u8> {
        let pages: Vec<TestPage> = pages.iter().map(|(m, r, c, res)| (*m, *r, c.to_vec(), *res, "")).collect();
        pdf_of(&pages, extra)
    }

    /// The same, each page's content stream with its own dictionary entries (a filter).
    pub fn pdf_of(pages: &[TestPage], extra: &[Vec<u8>]) -> Vec<u8> {
        let mut objects: Vec<(usize, Vec<u8>)> = Vec::new();
        let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
        objects.push((1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()));
        objects.push((2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()).into_bytes()));
        for (i, (media, rotate, content, res, filter)) in pages.iter().enumerate() {
            let [x0, y0, x1, y1] = media;
            let page = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [{x0} {y0} {x1} {y1}] /Rotate {rotate} /Contents {} 0 R /Resources << {res} >> >>",
                4 + 2 * i
            );
            objects.push((3 + 2 * i, page.into_bytes()));
            objects.push((4 + 2 * i, stream(filter, content)));
        }
        for (i, o) in extra.iter().enumerate() {
            objects.push((100 + i, o.clone()));
        }
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = vec![0usize; 101 + extra.len()];
        for (n, body) in &objects {
            offsets[*n] = out.len();
            out.extend(format!("{n} 0 obj\n").as_bytes());
            out.extend(body);
            out.extend(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
        for (n, off) in offsets.iter().enumerate().skip(1) {
            let used = objects.iter().any(|(m, _)| *m == n);
            out.extend(if used { format!("{off:010} 00000 n \n") } else { "0000000000 65535 f \n".to_owned() }.as_bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len()).as_bytes());
        out
    }

    /// A stream object with `dict` entries besides its length.
    pub fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend(data);
        out.extend(b"\nendstream");
        out
    }

    fn deflate(data: &[u8]) -> Vec<u8> {
        miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
    }

    const A4: [f64; 4] = [0.0, 0.0, 595.0, 842.0];

    fn page_of(data: &[u8]) -> Page {
        Pdf::from_bytes(data, "test.pdf").unwrap().page(1).unwrap()
    }

    fn bounds(s: &Shape) -> Bounds {
        s.bounds().unwrap()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_design_saved_as_pdf_comes_back_where_it_was() {
        use crate::design::{Basic, Design};
        let mut d = Design::default();
        let heart = d.add(Shape { rotation: 30.0, colour: [200, 30, 60], ..Shape::new(Basic::Heart.kind(), (60.0, 70.0)) });
        let img = image::RgbaImage::from_fn(40, 20, |x, _| image::Rgba(if x < 20 { [255, 0, 0, 255] } else { [0, 0, 255, 128] }));
        let mut p = Picture::from_bytes(crate::design::picture::tests::png(&img, None)).unwrap();
        (p.w, p.h) = (40.0, 20.0);
        let pic = d.add(Shape { x: 120.0, y: 50.0, rotation: 90.0, ..picture::shape(p, "Picture") });
        let page = page_of(&super::super::export::pdf(&d, "Heart"));
        assert!(near(page.size.0, d.material.w) && near(page.size.1, d.material.h), "{:?}", page.size);
        assert_eq!(page.shapes.len(), 2);
        let close = |a: Bounds, b: Bounds| [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1].iter().all(|v| v.abs() < 0.05);
        let was = |id| d.shapes.iter().find(|s| s.id == id).unwrap().bounds().unwrap();
        assert!(close(bounds(&page.shapes[0]), was(heart)), "{:?} {:?}", bounds(&page.shapes[0]), was(heart));
        assert_eq!(page.shapes[0].colour, [200, 30, 60]);
        let back = &page.shapes[1];
        let Kind::Image(p) = &back.kind else { panic!("a picture") };
        assert!(near(p.w, 40.0) && near(p.h, 20.0) && near(back.rotation, 90.0), "{p:?} {}", back.rotation);
        assert!(close(bounds(back), was(pic)), "{:?} {:?}", bounds(back), was(pic));
        let px = p.image().unwrap();
        assert_eq!((px.get_pixel(0, 0).0, px.get_pixel(39, 0).0), ([255, 0, 0, 255], [0, 0, 255, 128]), "its colours and see-through");
    }

    #[test]
    fn a_rectangle_comes_in_at_its_size_where_the_page_puts_it() {
        // An inch square, an inch in from the left and from the top of an A4 page, in red.
        let data = pdf(&[(A4, 0, b"1 0 0 rg 72 698 72 72 re f", "")], &[]);
        let page = page_of(&data);
        assert!(near(page.size.0, 595.0 * PT_MM) && near(page.size.1, 842.0 * PT_MM), "{:?}", page.size);
        assert_eq!(page.shapes.len(), 1);
        let s = &page.shapes[0];
        assert_eq!(s.colour, [255, 0, 0]);
        assert!(s.is_closed());
        let b = bounds(s);
        for (got, want) in [(b.x0, 25.4), (b.y0, 25.4), (b.x1, 50.8), (b.y1, 50.8)] {
            assert!(near(got, want), "{b:?}");
        }
        assert!(page.notes.is_empty(), "{:?}", page.notes);
    }

    #[test]
    fn curves_lines_and_closing_are_followed_and_strokes_take_their_colour() {
        // A stroked open curve in blue (c, v and y), and a closed triangle stroked green.
        let content = b"0 0 1 RG 100 700 m 150 750 200 750 250 700 c 260 690 270 680 v 280 670 300 650 y S \
            0 1 0 RG 100 500 m 200 500 l 150 600 l h S";
        let page = page_of(&pdf(&[(A4, 0, content, "")], &[]));
        assert_eq!(page.shapes.len(), 2);
        let (curve, tri) = (&page.shapes[0], &page.shapes[1]);
        assert_eq!((curve.colour, tri.colour), ([0, 0, 255], [0, 255, 0]));
        let Kind::Path { d } = &curve.kind else { panic!("a path") };
        assert_eq!(d.iter().filter(|e| matches!(e, El::Cubic(..))).count(), 3);
        assert!(!curve.is_closed() && tri.is_closed());
        // The triangle's top is 150 points across and 842 - 600 down, in millimetres.
        let b = bounds(tri);
        assert!(near(b.x0, 100.0 * PT_MM) && near(b.y0, 242.0 * PT_MM) && near(b.y1, 342.0 * PT_MM), "{b:?}");
    }

    #[test]
    fn transforms_are_followed_and_q_brings_the_last_back() {
        // Twice the size inside q … Q, turned a quarter inside that, then as it was.
        let content = b"q 2 0 0 2 0 0 cm 0 0 0 rg 10 10 10 10 re f q 0 1 -1 0 300 300 cm 0 0 36 18 re f Q Q 0 0 72 72 re f";
        let page = page_of(&pdf(&[([0.0, 0.0, 720.0, 720.0], 0, content, "")], &[]));
        assert_eq!(page.shapes.len(), 3);
        let (a, b, c) = (bounds(&page.shapes[0]), bounds(&page.shapes[1]), bounds(&page.shapes[2]));
        assert!(near(a.w(), 20.0 * PT_MM) && near(a.x0, 20.0 * PT_MM), "doubled: {a:?}");
        assert!(near(b.w(), 36.0 * PT_MM) && near(b.h(), 72.0 * PT_MM), "turned, so tall, and doubled: {b:?}");
        assert!(near(c.w(), 72.0 * PT_MM) && near(c.y1, 720.0 * PT_MM), "back as it was: {c:?}");
    }

    #[test]
    fn colours_come_from_grey_cmyk_and_colour_spaces() {
        let content = b"0.5 g 0 0 10 10 re f 0 1 1 0 k 20 0 10 10 re f /CS0 cs 0.2 0.4 0.6 sc 40 0 10 10 re f \
            /CS1 cs 1 scn 60 0 10 10 re f /Spot cs 0.5 scn 80 0 10 10 re f";
        let res = "/ColorSpace << /CS0 /DeviceRGB /CS1 [/Indexed /DeviceRGB 1 <000000FF8000>] /Spot [/Separation /Gold /DeviceRGB 100 0 R] >>";
        let func = b"<< /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [0.8 0.6 0] /N 1 >>".to_vec();
        let page = page_of(&pdf(&[(A4, 0, content, res)], &[func]));
        let colours: Vec<[u8; 3]> = page.shapes.iter().map(|s| s.colour).collect();
        assert_eq!(colours, vec![[128, 128, 128], [255, 0, 0], [51, 102, 153], [255, 128, 0], [230, 204, 128]]);
    }

    #[test]
    fn each_page_can_be_chosen_and_compressed_content_is_read() {
        let pages = [
            (A4, 0, b"0 0 10 10 re f".to_vec(), "", ""),
            ([0.0, 0.0, 300.0, 300.0], 0, deflate(b"0 0 1 rg 0 0 100 50 re f"), "", "/Filter /FlateDecode"),
        ];
        let data = pdf_of(&pages, &[]);
        let mut pdf = Pdf::from_bytes(&data, "pages.pdf").unwrap();
        assert_eq!(pdf.pages(), 2);
        let two = pdf.page(2).unwrap();
        assert_eq!(two.shapes.len(), 1);
        assert_eq!(two.shapes[0].colour, [0, 0, 255]);
        assert!(near(bounds(&two.shapes[0]).w(), 100.0 * PT_MM));
        assert!(near(two.size.0, 300.0 * PT_MM));
        assert!(two.notes.is_empty(), "{:?}", two.notes);
        assert_eq!(pdf.page(1).unwrap().shapes.len(), 1);
        assert!(pdf.page(3).is_err());
    }

    #[test]
    fn forms_are_drawn_where_they_are_placed() {
        // A form of a 10-point square, scaled by its matrix and placed twice.
        let form = stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Matrix [3 0 0 3 0 0]", b"0 0 10 10 re f");
        let content = b"q 1 0 0 1 100 100 cm /Fm0 Do Q q 1 0 0 1 300 100 cm /Fm0 Do Q";
        let page = page_of(&pdf(&[(A4, 0, content, "/XObject << /Fm0 100 0 R >>")], &[form]));
        assert_eq!(page.shapes.len(), 2);
        let b = bounds(&page.shapes[1]);
        assert!(near(b.w(), 30.0 * PT_MM) && near(b.x0, 300.0 * PT_MM), "{b:?}");
    }

    #[test]
    fn a_form_placing_itself_is_followed_only_so_far() {
        let form = stream("/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources << /XObject << /Me 100 0 R >> >>", b"0 0 1 1 re f /Me Do");
        let page = page_of(&pdf(&[(A4, 0, b"/Me Do", "/XObject << /Me 100 0 R >>")], &[form]));
        assert_eq!(page.shapes.len(), 1, "drawn once, not for ever");
    }

    #[test]
    fn text_that_isnt_outlined_is_left_out_and_said_so() {
        let content = b"BT /F1 12 Tf 72 700 Td (Hello) Tj ET BT 3 Tr (hidden) Tj ET 0 0 10 10 re f";
        let res = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >>";
        let data = pdf(&[(A4, 0, content, res)], &[]);
        let mut p = Pdf::from_bytes(&data, "text.pdf").unwrap();
        // With no Ghostscript to draw the text, it's left out.
        p.ghostscript = "magiccraft-no-such-program".into();
        let page = p.page(1).unwrap();
        assert_eq!(page.shapes.len(), 1);
        assert_eq!(page.notes.len(), 1, "{:?}", page.notes);
        assert_eq!(page.notes, ["Its text was left out: it isn't outlined, and Ghostscript isn't installed to outline it."]);
        assert_eq!(page.text, 1, "the hidden text doesn't count");
        // Choosing a page, text is counted but not yet said to be left out.
        let preview = p.preview(1).unwrap();
        assert!(preview.notes.is_empty() && preview.text == 1, "{:?}", preview.notes);
        // Without text, nothing's said.
        let plain = pdf(&[(A4, 0, b"BT 3 Tr (hidden) Tj ET", res)], &[]);
        assert!(page_of(&plain).notes.is_empty());
    }

    #[test]
    fn pictures_come_in_where_they_are_and_unreadable_ones_are_counted() {
        // 2 × 1 pixels of red and blue, drawn 144 × 72 points with its corner at (72, 72).
        let raw = deflate(&[255, 0, 0, 0, 0, 255]);
        let img = stream("/Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode", &raw);
        let jbig =
            stream("/Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode", b"xx");
        let content = b"q 144 0 0 72 72 72 cm /Im0 Do Q q 0 144 -72 0 400 400 cm /Im0 Do Q q 144 0 0 -72 72 400 cm /Im0 Do Q /Im1 Do";
        let page = page_of(&pdf(&[(A4, 0, content, "/XObject << /Im0 100 0 R /Im1 101 0 R >>")], &[img, jbig]));
        assert_eq!(page.shapes.len(), 3);
        let Kind::Image(p) = &page.shapes[0].kind else { panic!("a picture") };
        assert_eq!(p.px, [2, 1]);
        assert!(near(p.w, 144.0 * PT_MM) && near(p.h, 72.0 * PT_MM));
        let b = bounds(&page.shapes[0]);
        assert!(near(b.x0, 72.0 * PT_MM) && near(b.y1, (842.0 - 72.0) * PT_MM), "{b:?}");
        let img = p.image().unwrap();
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 255]);
        // Turned a quarter anticlockwise, its top to the left: 72 across and 144 down.
        let turned = &page.shapes[1];
        let tb = bounds(turned);
        assert!(near(tb.w(), 72.0 * PT_MM) && near(tb.h(), 144.0 * PT_MM), "{tb:?}");
        assert!(near(turned.rotation, 270.0) && turned.sy == 1.0, "{} {}", turned.rotation, turned.sy);
        assert!(near(tb.x0, 328.0 * PT_MM) && near(tb.y1, (842.0 - 400.0) * PT_MM), "{tb:?}");
        // Upside down: flipped, not turned.
        let flipped = &page.shapes[2];
        assert!(near(flipped.rotation, 0.0) && flipped.sy == -1.0, "{} {}", flipped.rotation, flipped.sy);
        assert!(near(bounds(flipped).y0, (842.0 - 400.0) * PT_MM), "{:?}", bounds(flipped));
        assert_eq!(page.notes, ["A picture of a kind MagicCraft can't read was left out."]);
    }

    #[test]
    fn a_gradient_fills_its_clipping_path() {
        let shading = b"<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 100 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >> >>".to_vec();
        let content = b"q 0 0 100 50 re W n /Sh0 sh Q";
        let page = page_of(&pdf(&[(A4, 0, content, "/Shading << /Sh0 100 0 R >>")], &[shading]));
        assert_eq!(page.shapes.len(), 1);
        assert_eq!(page.shapes[0].colour, [255, 0, 0]);
        assert!(near(bounds(&page.shapes[0]).w(), 100.0 * PT_MM));
    }

    #[test]
    fn a_turned_page_is_read_the_way_up_it_shows() {
        // A landscape page stored portrait, turned a quarter clockwise to show.
        let page = page_of(&pdf(&[([0.0, 0.0, 200.0, 100.0], 90, b"0 0 10 20 re f", "")], &[]));
        assert!(near(page.size.0, 100.0 * PT_MM) && near(page.size.1, 200.0 * PT_MM), "{:?}", page.size);
        let b = bounds(&page.shapes[0]);
        // The bottom-left corner of the stored page is the top-left of the shown one.
        assert!(near(b.x0, 0.0) && near(b.y0, 0.0) && near(b.w(), 20.0 * PT_MM) && near(b.h(), 10.0 * PT_MM), "{b:?}");
    }

    #[test]
    fn illustrator_files_without_pdf_content_say_how_to_save_them() {
        let content = b"BT /F1 12 Tf 72 700 Td (This is an Adobe Illustrator File that was saved without PDF Content.) Tj ET";
        let data = pdf(&[(A4, 0, content, "")], &[]);
        let err = Pdf::from_bytes(&data, "logo.ai").unwrap().page(1).unwrap_err();
        assert!(err.contains("Create PDF Compatible File"), "{err}");
    }

    #[test]
    fn postscript_needs_ghostscript() {
        let dir = std::env::temp_dir().join(format!("pdf-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let eps = dir.join("star.eps");
        std::fs::write(&eps, b"%!PS-Adobe-3.0 EPSF-3.0\n%%BoundingBox: 0 0 100 100\nnewpath 0 0 moveto 100 100 lineto stroke\n").unwrap();
        let err = Pdf::open_with(&eps, "magiccraft-no-such-program").unwrap_err();
        assert_eq!(
            err,
            "star.eps is PostScript, which MagicCraft reads through Ghostscript.\nGhostscript isn't installed: install ghostscript, or save it as PDF or SVG and import that."
        );
        let old_ai = dir.join("old.ai");
        std::fs::write(&old_ai, b"%!PS-Adobe-2.0\n%%Creator: Adobe Illustrator(TM) 3.2\n").unwrap();
        let err = Pdf::open_with(&old_ai, "magiccraft-no-such-program").unwrap_err();
        assert!(err.starts_with("old.ai is an old Illustrator file, in PostScript, which"), "{err}");
        let junk = dir.join("junk.pdf");
        std::fs::write(&junk, b"hello").unwrap();
        assert!(Pdf::open(&junk).unwrap_err().contains("isn't a PDF"));
        assert_eq!(
            ghostscript_args(true),
            [
                "-q",
                "-dSAFER",
                "-dBATCH",
                "-dNOPAUSE",
                "-sstdout=%stderr",
                "-sDEVICE=pdfwrite",
                "-dNoOutputFonts",
                "-dAutoRotatePages=/None",
                "-dEPSCrop",
                "-sOutputFile=-",
                "-"
            ]
        );
        assert!(is_postscript(&[0xC5, 0xD0, 0xD3, 0xC6, 0, 0]) && !is_postscript(b"%PDF-1.4"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_illustrator_file_saved_as_pdf_reads_like_any_pdf() {
        let dir = std::env::temp_dir().join(format!("pdf-import-illustrator-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let logo = dir.join("logo.ai");
        std::fs::write(&logo, pdf(&[(A4, 0, b"0 1 0 0 k 0 0 72 72 re f", "")], &[])).unwrap();
        let mut p = Pdf::open(&logo).unwrap();
        let page = p.page(1).unwrap();
        assert_eq!(page.shapes.len(), 1);
        assert_eq!(page.shapes[0].colour, [255, 0, 255]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
