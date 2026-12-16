//! GPGL command builder for the Cameo 4 / Cameo 5 family.
//!
//! Pure functions only: nothing here touches the device, so the exact byte stream is easy to test.
//! The command set and its order follow the protocol notes published by the open-source
//! inkscape-silhouette and py_silhouette drivers (see the README's credits).
//!
//! Coordinates are in device units: 20 per millimetre. Move and draw commands take the vertical
//! (feed direction) coordinate first: `M<y>,<x>` and `D<y>,<x>`.

use serde::{Deserialize, Serialize};

use crate::cutpaths::Path;
use crate::layout::RegMarks;

pub const ETX: u8 = 0x03;
pub const ESC: u8 = 0x1b;
/// Reset and initialise.
pub const CMD_INIT: [u8; 2] = [ESC, 0x04];
/// Status query: `0` ready, `1` moving, `2` no media loaded.
pub const CMD_STATUS: [u8; 2] = [ESC, 0x05];
/// Tool query: the tool types in holder 1 and 2, such as `2,0`.
pub const CMD_TOOLS: [u8; 2] = [ESC, 0x15];
/// The cutter's answer when it has found all three registration marks.
pub const REG_FOUND: &[u8] = b"    0";

pub const UNITS_PER_MM: f64 = 20.0;
/// The USB vendor of every Silhouette cutter but the Cameo 5 Alpha's.
pub const GRAPHTEC_VENDOR_ID: u16 = 0x0b4d;
/// The USB vendor of the Cameo 5 Alpha and Alpha Plus.
pub const ALPHA_VENDOR_ID: u16 = 0x3844;
/// Every USB vendor a supported cutter has: the udev rule in packaging/ lists the same.
pub const USB_VENDOR_IDS: [u16; 2] = [GRAPHTEC_VENDOR_ID, ALPHA_VENDOR_ID];
/// How far before the expected mark position the sensor starts searching.
pub const REG_SEARCH_MARGIN_MM: f64 = 10.0;
/// The longest material cut without a mat. inkscape-silhouette gives the Cameo 4 and 5 a
/// `length_mm` of 3000 (silhouette/Graphtec.py, `DEVICE`), the cutting area it sets for
/// media with no mat.
pub const MAX_ROLL_MM: f64 = 3000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutterModel {
    pub name: &'static str,
    pub vendor_id: u16,
    pub product_id: u16,
    /// Widest media without a mat, in tenths of a millimetre.
    pub width_tenth_mm: u32,
    pub two_tool_holders: bool,
    pub max_force: u32,
    pub max_speed: u32,
    /// What it's called over Bluetooth where that isn't its name, as it names itself there
    /// and in its answer to the version query.
    pub bluetooth_name: Option<&'static str>,
}

const fn model(name: &'static str, product_id: u16, width_tenth_mm: u32, two_tool_holders: bool) -> CutterModel {
    CutterModel {
        name,
        vendor_id: GRAPHTEC_VENDOR_ID,
        product_id,
        width_tenth_mm,
        two_tool_holders,
        max_force: 33,
        max_speed: 30,
        bluetooth_name: None,
    }
}

/// The Cameo 5 Alpha and Alpha Plus: a USB vendor of their own, and a force up to 40
/// (inkscape-silhouette's `silhouette/Graphtec.py`, `DEVICE`, `max_pressure`).
const fn alpha(name: &'static str, product_id: u16, width_tenth_mm: u32) -> CutterModel {
    CutterModel { vendor_id: ALPHA_VENDOR_ID, max_force: 40, ..model(name, product_id, width_tenth_mm, true) }
}

/// Cutters that speak the Cameo 4 command set.
pub const MODELS: [CutterModel; 10] = [
    model("Cameo 5", 0x1140, 3302, true),
    model("Cameo 5 Plus", 0x1141, 3720, true),
    alpha("Cameo 5 Alpha", 0x0001, 3302),
    alpha("Cameo 5 Alpha Plus", 0x0002, 3720),
    model("Cameo 4", 0x1137, 3048, true),
    model("Cameo 4 Plus", 0x1138, 3720, true),
    model("Cameo 4 Pro", 0x1139, 6000, true),
    CutterModel { bluetooth_name: Some("Cameo Pro Mark2"), ..model("Cameo Pro MK II", 0x1146, 6090, true) },
    model("Portrait 3", 0x113a, 2030, false),
    model("Portrait 4", 0x113f, 2160, false),
];

/// The model with these USB vendor and product numbers.
pub fn model_for_usb(vendor_id: u16, product_id: u16) -> Option<CutterModel> {
    MODELS.iter().copied().find(|m| m.vendor_id == vendor_id && m.product_id == product_id)
}

/// The model a cutter names over Bluetooth: in the name it shows there, "CAMEO 5
/// ALPHA-728461C", or in its answer to the version query, "CAMEO 5 ALPHA V1.02". Words
/// are matched whole, letters and numbers apart ("Portrait4" is "Portrait 4"), with any
/// case, and the model that names the most of them wins: the Cameo 5 Alpha Plus over the
/// Cameo 5 Alpha, and that over the Cameo 5.
pub fn model_for_bluetooth(name: &str) -> Option<CutterModel> {
    let words = name_words(name);
    MODELS
        .iter()
        .filter_map(|m| {
            let model = name_words(m.bluetooth_name.unwrap_or(m.name));
            let named = !model.is_empty() && words.windows(model.len()).any(|w| w == model.as_slice());
            named.then_some((model.len(), m))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, m)| *m)
}

/// Whether a Bluetooth device's name looks like a Silhouette cutter's, model known or not.
pub fn looks_like_cutter(name: &str) -> bool {
    name_words(name).iter().any(|w| w == "CAMEO" || w == "PORTRAIT")
}

/// A name in upper case, split into runs of letters and runs of digits.
fn name_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut last: Option<bool> = None;
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        if !c.is_ascii_alphanumeric() {
            last = None;
            continue;
        }
        match words.last_mut() {
            Some(w) if last == Some(digit) => w.push(c.to_ascii_uppercase()),
            _ => words.push(c.to_ascii_uppercase().to_string()),
        }
        last = Some(digit);
    }
    words
}

/// Name of a tool code returned by the tool query.
pub fn tool_name(code: u32) -> &'static str {
    match code {
        0 => "empty",
        1 => "ratchet blade",
        2 => "AutoBlade",
        3 => "deep-cut blade",
        4 => "kraft blade",
        5 => "rotary blade",
        7 => "pen",
        _ => "unknown tool",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mat {
    #[default]
    #[serde(rename = "12x12")]
    Mat12x12,
    #[serde(rename = "12x24")]
    Mat12x24,
    None,
}

impl Mat {
    pub const ALL: [Mat; 3] = [Mat::Mat12x12, Mat::Mat12x24, Mat::None];

    pub fn label(self) -> &'static str {
        match self {
            Mat::Mat12x12 => "12 × 12 in mat",
            Mat::Mat12x24 => "12 × 24 in mat",
            Mat::None => "No mat",
        }
    }

    /// The `TG` code, and the cutting area as (length, width) in mm, or None to use the media.
    fn spec(self) -> (u8, Option<(f64, f64)>) {
        match self {
            Mat::Mat12x12 => (1, Some((304.8, 304.8))),
            Mat::Mat12x24 => (2, Some((609.6, 304.8))),
            Mat::None => (0, None),
        }
    }
}

/// Blade and calibration settings, as the Cutting section shows them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CutSettings {
    /// 1–33.
    pub force: u32,
    /// 1–30.
    pub speed: u32,
    /// AutoBlade depth 0–10.
    pub depth: u32,
    pub autoblade: bool,
    pub passes: u32,
    pub tool_holder: u32,
    /// Swivel-blade compensation. 0.9 mm suits the standard blades.
    pub blade_offset_mm: f64,
    pub overcut_mm: f64,
    pub mat: Mat,
    pub track_enhancing: bool,
    /// Calibration: positive moves cuts right.
    pub offset_x_mm: f64,
    /// Calibration: positive moves cuts down.
    pub offset_y_mm: f64,
    /// Calibration: stretch and skew, as in `cutpaths::Correction`.
    pub stretch: [f64; 4],
    /// What the other tools do, and scoring.
    pub tools: super::tools::Tools,
    /// The kiss cut: through a sticker, not its backing.
    #[serde(skip_serializing_if = "Kiss::is_start")]
    pub kiss: Kiss,
    /// Where to feed the material out to when the cut is done, in mm down from the origin:
    /// set for a cut from the roll, which ends below the cut rather than going home. Part of
    /// a job, not a setting.
    #[serde(skip)]
    pub feed_out_mm: Option<f64>,
}

impl Default for CutSettings {
    fn default() -> Self {
        Self {
            force: 30,
            speed: 10,
            depth: 7,
            autoblade: true,
            passes: 2,
            tool_holder: 1,
            blade_offset_mm: 0.9,
            overcut_mm: 1.0,
            mat: Mat::Mat12x12,
            track_enhancing: false,
            offset_x_mm: 0.0,
            offset_y_mm: 0.0,
            stretch: [0.0; 4],
            tools: super::tools::Tools::default(),
            kiss: Kiss::default(),
            feed_out_mm: None,
        }
    }
}

impl CutSettings {
    pub fn correction(&self) -> crate::cutpaths::Correction {
        crate::cutpaths::Correction { dx: self.offset_x_mm, dy: self.offset_y_mm, stretch: self.stretch }
    }

    pub fn set_correction(&mut self, c: &crate::cutpaths::Correction) {
        (self.offset_x_mm, self.offset_y_mm, self.stretch) = (c.dx, c.dy, c.stretch);
    }

    /// The settings for a kiss cut: the kiss cut's depth, force, speed and passes, the rest
    /// as they are.
    pub fn kissing(&self) -> CutSettings {
        let k = self.kiss;
        CutSettings { depth: k.depth, force: k.force, speed: k.speed, passes: k.passes, ..self.clone() }
    }
}

/// A kiss cut's blade settings: through a sticker but not its backing. Kept with the
/// material, as the blade settings are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kiss {
    /// 1–33.
    pub force: u32,
    /// 1–30.
    pub speed: u32,
    /// AutoBlade depth 0–10.
    pub depth: u32,
    pub passes: u32,
}

impl Default for Kiss {
    /// Sticker paper's, as it starts: the same numbers as its blade settings in
    /// `materials::BUILT_IN`.
    fn default() -> Self {
        Self { force: 14, speed: 8, depth: 3, passes: 1 }
    }
}

impl Kiss {
    fn is_start(&self) -> bool {
        *self == Self::default()
    }
}

pub fn units(mm: f64) -> i64 {
    (mm * UNITS_PER_MM).round() as i64
}

/// Join commands, each ended by ETX.
pub fn encode<S: AsRef<str>>(commands: &[S]) -> Vec<u8> {
    let mut out = Vec::new();
    for c in commands {
        out.extend_from_slice(c.as_ref().as_bytes());
        out.push(ETX);
    }
    out
}

pub fn mat_commands(mat: Mat, model: &CutterModel) -> Vec<String> {
    let (code, area) = mat.spec();
    let (length, width) = area.unwrap_or((MAX_ROLL_MM, f64::from(model.width_tenth_mm) / 10.0));
    vec![format!("TG{code}"), "FN0".into(), "TB50,0".into(), "\\0,0".into(), format!("Z{},{}", units(length), units(width))]
}

pub fn tool_commands(model: &CutterModel, s: &CutSettings) -> Vec<String> {
    setup(model, s, false)
}

/// The commands to set up a pen in the holder `s` names, as inkscape-silhouette's
/// `silhouette/Graphtec.py` does in `setup()` for a pen: corners aren't sharpened (`FF0,0`,
/// twice) and there's no blade tip to allow for (`FC0,1`), nor a depth to set.
pub fn pen_commands(model: &CutterModel, s: &CutSettings) -> Vec<String> {
    setup(model, &CutSettings { blade_offset_mm: 0.0, autoblade: false, ..s.clone() }, true)
}

fn setup(model: &CutterModel, s: &CutSettings, pen: bool) -> Vec<String> {
    let t = s.tool_holder.clamp(1, if model.two_tool_holders { 2 } else { 1 });
    let sharpen = u32::from(!pen);
    let force = s.force.clamp(1, model.max_force);
    let speed = s.speed.clamp(1, model.max_speed);
    let mut c = Vec::new();
    if model.two_tool_holders {
        c.push(format!("J{t}"));
    }
    c.extend([
        format!("FX{force},{t}"),
        "TJ0".into(), // acceleration
        format!("!{speed},{t}"),
        format!("FC0,1,{t}"),                 // cutter offset, first pass
        format!("FE0,{t}"),                   // don't lift at corners
        format!("FF{sharpen},0,{t}"),         // sharpen corners: start
        format!("FF{sharpen},{sharpen},{t}"), // sharpen corners: start, end
        format!("FX{force},{t}"),
        "TJ3".into(),
        format!("FC{},1,{t}", units(s.blade_offset_mm.clamp(0.0, 2.3))), // cutter offset for the blade
    ]);
    if s.autoblade && t == 1 {
        c.push(format!("TF{},{t}", s.depth.min(10)));
    }
    if s.track_enhancing {
        c.push("FY0".into());
    }
    c
}

/// Describe the marks and start the automatic search. The cutter answers [`REG_FOUND`] when it
/// has all three; from then on (0, 0) is the top-left corner of the square.
pub fn registration_commands(marks: &RegMarks) -> Vec<String> {
    vec![
        "TB50,0".into(),
        "TB99".into(),
        "TB52,2".into(),                            // mark style: square and two brackets
        format!("TB51,{}", units(marks.length)),    // bracket arm length
        format!("TB53,{}", units(marks.thickness)), // bracket line thickness
        "TB55,1".into(),
        format!(
            "TB123,{},{},{},{}",
            units(marks.height),
            units(marks.width),
            units((marks.y - REG_SEARCH_MARGIN_MM).max(0.0)),
            units((marks.x - REG_SEARCH_MARGIN_MM).max(0.0))
        ),
    ]
}

/// Move to the start of each path, then cut through its points. Paths are in cutter
/// coordinates (mm, relative to the registration origin).
pub fn path_commands(paths: &[Path]) -> Vec<String> {
    let mut out = Vec::new();
    for path in paths {
        let mut pts: Vec<(i64, i64)> = Vec::with_capacity(path.len());
        for &(x, y) in path {
            let p = (units(x), units(y));
            if pts.last() != Some(&p) {
                pts.push(p);
            }
        }
        let mut it = pts.iter();
        let (Some(&(x0, y0)), true) = (it.next(), pts.len() >= 2) else { continue };
        out.push(format!("M{y0},{x0}"));
        out.extend(it.map(|(x, y)| format!("D{y},{x}")));
    }
    out
}

/// Feed the material out to `below_mm` (the bottom of the cut), with the tool up, rather
/// than going home: so a cut from the roll can be cut off there. This is how
/// inkscape-silhouette ends a plot by default (silhouette/Graphtec.py, `plot()`, endposition
/// 'below': `move_mm_cmd(bbox['lly'] + end_paper_offset, 0)` and then `SO0`).
pub fn feed_out_commands(below_mm: f64) -> Vec<String> {
    vec![format!("M{},0", units(below_mm.max(0.0))), "SO0".into()]
}

/// Lift the tool and return to the origin, as at the end of every job.
pub fn home_commands() -> Vec<String> {
    ["L0", "\\0,0", "M0,0", "J0", "FN0", "TB50,0"].iter().map(|s| (*s).to_owned()).collect()
}

/// Split an encoded stream into pieces of at most `max` bytes that end on a command boundary.
pub fn chunk(data: &[u8], max: usize) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        if rest.len() <= max {
            out.push(rest);
            break;
        }
        let window = rest.get(..max).unwrap_or(rest);
        // Cut after the last ETX in the window; a single over-long command goes whole.
        let end = match window.iter().rposition(|&b| b == ETX) {
            Some(i) => i + 1,
            None => rest.iter().position(|&b| b == ETX).map_or(rest.len(), |i| i + 1),
        };
        let (head, tail) = rest.split_at(end.min(rest.len()));
        out.push(head);
        rest = tail;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{LayoutSettings, compute_layout};

    const CAMEO5: CutterModel = MODELS[0];

    #[test]
    fn tool_setup_matches_the_documented_sequence() {
        let s = CutSettings { force: 15, speed: 10, depth: 5, ..Default::default() };
        assert_eq!(
            tool_commands(&CAMEO5, &s),
            ["J1", "FX15,1", "TJ0", "!10,1", "FC0,1,1", "FE0,1", "FF1,0,1", "FF1,1,1", "FX15,1", "TJ3", "FC18,1,1", "TF5,1"]
        );
    }

    #[test]
    fn a_pen_is_set_up_without_sharp_corners_offset_or_depth() {
        let s = CutSettings { force: 18, speed: 10, tool_holder: 2, ..Default::default() };
        assert_eq!(pen_commands(&CAMEO5, &s), ["J2", "FX18,2", "TJ0", "!10,2", "FC0,1,2", "FE0,2", "FF0,0,2", "FF0,0,2", "FX18,2", "TJ3", "FC0,1,2"]);
        // Even in holder 1, where a blade would have its depth set.
        let s = CutSettings { tool_holder: 1, ..s };
        assert!(!pen_commands(&CAMEO5, &s).iter().any(|x| x.starts_with("TF")));
    }

    #[test]
    fn settings_are_clamped_to_the_machine() {
        let s = CutSettings { force: 99, speed: 0, depth: 40, tool_holder: 2, autoblade: true, ..Default::default() };
        let c = tool_commands(&CAMEO5, &s);
        assert!(c.contains(&"FX33,2".to_owned()) && c.contains(&"!1,2".to_owned()));
        assert!(!c.iter().any(|x| x.starts_with("TF")), "AutoBlade depth is only for holder 1");
        let portrait = model_for_usb(GRAPHTEC_VENDOR_ID, 0x113f).unwrap();
        assert!(!tool_commands(&portrait, &s).iter().any(|x| x.starts_with('J')));
    }

    #[test]
    fn models_are_known_by_their_usb_numbers() {
        assert_eq!(model_for_usb(0x0b4d, 0x1140).unwrap().name, "Cameo 5");
        let alpha = model_for_usb(0x3844, 0x0001).unwrap();
        assert_eq!((alpha.name, alpha.width_tenth_mm, alpha.two_tool_holders, alpha.max_force), ("Cameo 5 Alpha", 3302, true, 40));
        let plus = model_for_usb(0x3844, 0x0002).unwrap();
        assert_eq!((plus.name, plus.width_tenth_mm, plus.two_tool_holders, plus.max_force), ("Cameo 5 Alpha Plus", 3720, true, 40));
        // The product number alone isn't enough: it's the vendor's own.
        assert_eq!(model_for_usb(0x0b4d, 0x0001), None);
        assert_eq!(model_for_usb(0x3844, 0x1140), None);
        assert!(MODELS.iter().all(|m| USB_VENDOR_IDS.contains(&m.vendor_id)));
        // The Alpha's force goes up to 40.
        let s = CutSettings { force: 99, ..Default::default() };
        assert!(tool_commands(&alpha, &s).contains(&"FX40,1".to_owned()));
    }

    #[test]
    fn models_are_known_by_their_bluetooth_names_and_version_answers() {
        let name = |n: &str| model_for_bluetooth(n).map(|m| m.name);
        assert_eq!(name("CAMEO 5 ALPHA-728461C"), Some("Cameo 5 Alpha"));
        assert_eq!(name("CAMEO 5 ALPHA V1.02    "), Some("Cameo 5 Alpha"));
        assert_eq!(name("CAMEO 5 ALPHA PLUS V1.02"), Some("Cameo 5 Alpha Plus"));
        assert_eq!(name("cameo 5 plus-0042"), Some("Cameo 5 Plus"));
        assert_eq!(name("CAMEO 5-123456"), Some("Cameo 5"));
        assert_eq!(name("CAMEO 4 PRO V1.10"), Some("Cameo 4 Pro"));
        assert_eq!(name("CAMEO PRO MARK2"), Some("Cameo Pro MK II"));
        assert_eq!(name("Portrait4"), Some("Portrait 4"));
        assert_eq!(name("Portrait 3 V1.05"), Some("Portrait 3"));
        // A number run into the model's is another model's.
        assert_eq!(name("CAMEO 52"), None);
        assert_eq!(name("CAMEO 3 V1.60"), None);
        assert_eq!(name("Pixel Buds"), None);
        assert!(looks_like_cutter("CAMEO 3 V1.60") && looks_like_cutter("Portrait2-1234") && !looks_like_cutter("Cameos"));
    }

    #[test]
    fn mats_set_the_cutting_area() {
        assert_eq!(mat_commands(Mat::Mat12x12, &CAMEO5), ["TG1", "FN0", "TB50,0", "\\0,0", "Z6096,6096"]);
        assert_eq!(mat_commands(Mat::Mat12x24, &CAMEO5).last().unwrap(), "Z12192,6096");
        assert_eq!(mat_commands(Mat::None, &CAMEO5).last().unwrap(), "Z60000,6604");
    }

    #[test]
    fn registration_describes_the_printed_marks() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let c = registration_commands(&l.marks);
        assert_eq!(c[..6], ["TB50,0", "TB99", "TB52,2", "TB51,158", "TB53,10", "TB55,1"]);
        // Letter landscape, marks 8 mm in: 199.9 × 263.4 mm, search from the sheet corner.
        assert_eq!(c[6], "TB123,3998,5268,0,0");
    }

    #[test]
    fn paths_become_moves_and_draws_vertical_first() {
        let c = path_commands(&[vec![(1.0, 2.0), (1.0, 2.0), (3.0, 2.0), (3.0, 4.0)], vec![(5.0, 5.0)]]);
        assert_eq!(c, ["M40,20", "D40,60", "D80,60"]);
    }

    #[test]
    fn chunks_end_on_command_boundaries() {
        let data = encode(&(0..500).map(|i| format!("D{i},{i}")).collect::<Vec<_>>());
        let chunks = chunk(&data, 1024);
        assert!(chunks.len() > 1);
        assert_eq!(chunks.concat(), data);
        for c in &chunks {
            assert!(c.len() <= 1024);
            assert_eq!(c.last(), Some(&ETX));
        }
    }
}
