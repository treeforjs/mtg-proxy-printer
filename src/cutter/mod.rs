//! Driving the cutter: transports (USB, Bluetooth LE or a dry run), and the print-and-cut job.

pub mod bluetooth;
pub mod gpgl;
pub mod tools;
pub mod usb;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::cutpaths::Path;
use crate::layout::RegMarks;
use gpgl::{CutSettings, CutterModel, ETX};

pub use bluetooth::{BluetoothCutter, BluetoothTransport};
pub use usb::{UsbCutter, UsbTransport};

/// Largest piece of a path stream sent in one go. The cutter's input buffer is small; waiting for
/// it to finish each piece keeps the writes from timing out on long jobs, and a job can stop
/// between pieces. Over Bluetooth a piece takes a few seconds.
pub const CHUNK_BYTES: usize = 1024;
const REGISTRATION_TIMEOUT: Duration = Duration::from_secs(60);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug)]
pub enum CutterError {
    NotFound,
    PermissionDenied(String),
    Busy(String),
    Io(String),
    /// USB itself isn't available (no /sys/bus/usb, as in some sandboxes).
    Usb(String),
    /// Bluetooth is switched off.
    BluetoothOff,
    /// Bluetooth can't be used: why, in words.
    Bluetooth(String),
    /// The cutter (its Bluetooth name) is known to the system, but not paired.
    NotPaired(String),
    /// The cutter (named) turned down this computer's pairing.
    PairingLost(String),
    /// The cutter (named) didn't answer over Bluetooth.
    OutOfRange(String),
    /// The Bluetooth connection to the cutter (named) dropped.
    Disconnected(String),
    /// A cutter the app has no model for: what it calls itself.
    Unknown(String),
    Timeout(&'static str),
    MarksNotFound(String),
    NoMedia,
    Cancelled,
    /// The job needs a pen and a blade, and the cutter (named) holds one tool at a time.
    OneHolder(&'static str),
    /// A holder has a tool in it (named) other than the one the job needs there.
    WrongTool {
        holder: u32,
        found: &'static str,
        wanted: &'static str,
    },
}

impl std::fmt::Display for CutterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CutterError::NotFound => {
                f.write_str("No cutter found. Switch the Cameo on, and connect it with its USB cable or pair it in your system's Bluetooth settings.")
            }
            CutterError::PermissionDenied(d) => write!(
                f,
                "No permission to use the cutter on USB ({d}). Install the udev rule from the packaging folder, then unplug the cutter and plug it back in."
            ),
            CutterError::Busy(d) => write!(
                f,
                "The cutter is in use by another program ({d}). Close any other program using it, such as Silhouette's own tools, or a print queue made for it."
            ),
            CutterError::Io(d) => write!(f, "Lost contact with the cutter: {d}"),
            CutterError::Usb(d) => write!(f, "Couldn't look for USB devices: {d}"),
            CutterError::BluetoothOff => {
                f.write_str("Bluetooth is off. Turn it on in your system's Bluetooth settings, or connect the cutter with its USB cable.")
            }
            CutterError::Bluetooth(d) => write!(f, "Couldn't use Bluetooth: {d}."),
            CutterError::NotPaired(name) => write!(
                f,
                "The cutter {name} isn't paired with this computer. Pair it in your system's Bluetooth settings, then try again: MagicCraft doesn't pair cutters itself."
            ),
            CutterError::PairingLost(name) => write!(
                f,
                "The cutter {name} no longer accepts this computer's pairing. Remove it in your system's Bluetooth settings, pair it again, then try again."
            ),
            CutterError::OutOfRange(name) => {
                write!(f, "Couldn't reach the cutter {name} over Bluetooth. Check it's switched on and within a few metres, then try again.")
            }
            CutterError::Disconnected(name) => write!(
                f,
                "The Bluetooth connection to the cutter {name} dropped. Check it's switched on and within range. If it stopped part way through, unload the mat and check it before you cut again."
            ),
            CutterError::Unknown(d) => write!(f, "MagicCraft doesn't know this cutter: {d}."),
            CutterError::Timeout(what) => write!(f, "The cutter didn't answer while {what}."),
            CutterError::MarksNotFound(r) => write!(
                f,
                "The cutter couldn't find the registration marks{}. Check the sheet is square on the mat, the marks printed dark and nothing covers them.",
                if r.is_empty() { String::new() } else { format!(" (it answered {r})") }
            ),
            CutterError::NoMedia => f.write_str("No mat loaded. Load the mat with the printed sheet and try again."),
            CutterError::Cancelled => f.write_str("Cutting cancelled."),
            CutterError::OneHolder(model) => write!(
                f,
                "The {model} holds one tool at a time, so it can't swap the pen or stylus for the blade by itself. Do each tool's shapes as a job of their own: hide the others, put the tool in, and start again."
            ),
            CutterError::WrongTool { holder, found, wanted } => write!(
                f,
                "Tool holder {holder} has the {found} in it, where the job needs the {wanted}. Put the {wanted} in, or change what the Cut step says is in each holder, and start again."
            ),
        }
    }
}

impl std::error::Error for CutterError {}

/// A byte pipe to the cutter.
pub trait Transport: Send {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError>;
    /// Whatever bytes arrive within `timeout`; empty if none did.
    fn read(&mut self, timeout: Duration) -> Result<Vec<u8>, CutterError>;
    fn model(&self) -> CutterModel;
    fn description(&self) -> String;
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
        (**self).write(data)
    }

    fn read(&mut self, timeout: Duration) -> Result<Vec<u8>, CutterError> {
        (**self).read(timeout)
    }

    fn model(&self) -> CutterModel {
        (**self).model()
    }

    fn description(&self) -> String {
        (**self).description()
    }
}

/// A cutter found on USB or Bluetooth.
#[derive(Clone, Debug, PartialEq)]
pub enum FoundCutter {
    Usb(UsbCutter),
    Bluetooth(BluetoothCutter),
}

impl FoundCutter {
    fn model_name(&self) -> &'static str {
        match self {
            FoundCutter::Usb(c) => c.model.name,
            FoundCutter::Bluetooth(c) => c.model.map_or("Silhouette cutter", |m| m.name),
        }
    }

    /// Its model, with "Bluetooth" beside it on Bluetooth: "Cameo 5 Alpha (Bluetooth)".
    pub fn name(&self) -> String {
        match self {
            FoundCutter::Usb(_) => self.model_name().to_owned(),
            FoundCutter::Bluetooth(_) => format!("{} (Bluetooth)", self.model_name()),
        }
    }

    /// With where it is: "Cameo 5 (USB bus 1 device 4)", or "Cameo 5 Alpha (Bluetooth: CAMEO 5
    /// ALPHA-3F09A2E)", with the name the system's Bluetooth settings show.
    pub fn label(&self) -> String {
        match self {
            FoundCutter::Usb(c) => c.label(),
            FoundCutter::Bluetooth(c) => format!("{} (Bluetooth: {})", self.model_name(), c.name),
        }
    }

    /// What the settings remember it by: its serial number on USB, its address on Bluetooth.
    pub fn id(&self) -> String {
        match self {
            FoundCutter::Usb(c) => format!("usb:{}", c.serial.clone().unwrap_or_else(|| format!("{}-{}", c.bus, c.address))),
            FoundCutter::Bluetooth(c) => format!("bluetooth:{}", c.address),
        }
    }

    pub fn is_bluetooth(&self) -> bool {
        matches!(self, FoundCutter::Bluetooth(_))
    }

    /// It can be cut with: it's on USB, or paired over Bluetooth.
    pub fn ready(&self) -> bool {
        match self {
            FoundCutter::Usb(_) => true,
            FoundCutter::Bluetooth(c) => c.paired,
        }
    }

    /// Why it can't be cut with, if it can't.
    pub fn problem(&self) -> Option<CutterError> {
        match self {
            FoundCutter::Bluetooth(c) if !c.paired => Some(CutterError::NotPaired(c.name.clone())),
            _ => None,
        }
    }
}

/// What a look for cutters found, on USB and over Bluetooth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    /// On USB first, then the paired Bluetooth cutters, then others seen nearby.
    pub found: Vec<FoundCutter>,
    /// Bluetooth is there but switched off: its cutters can't be used, so none are listed.
    pub bluetooth_off: bool,
    /// Why USB or Bluetooth couldn't be looked at, a sentence each.
    pub problems: Vec<String>,
}

impl Search {
    /// The cutter a job uses: the one chosen before (by [`FoundCutter::id`]) if it's here;
    /// otherwise one on USB, which is faster than Bluetooth; otherwise a paired Bluetooth one.
    pub fn pick(&self, chosen: Option<&str>) -> Option<&FoundCutter> {
        chosen
            .and_then(|id| self.found.iter().find(|f| f.id() == id))
            .or_else(|| self.found.iter().find(|f| !f.is_bluetooth()))
            .or_else(|| self.found.iter().find(|f| f.ready()))
            .or_else(|| self.found.first())
    }

    /// Why it's that one, when there's a cutter on both USB and Bluetooth.
    pub fn why(&self, chosen: Option<&str>) -> Option<&'static str> {
        let picked = self.pick(chosen)?;
        let both = self.found.iter().any(|f| f.is_bluetooth() && f.ready()) && self.found.iter().any(|f| !f.is_bluetooth());
        match (both, picked.is_bluetooth()) {
            (false, _) => None,
            (true, false) => Some("It's on Bluetooth too: MagicCraft cuts over USB, which is faster."),
            (true, true) => Some("It's on USB too, which is faster: choose it to cut over USB."),
        }
    }

    /// Why there's nothing to cut with, when there isn't.
    pub fn nothing(&self) -> CutterError {
        if self.bluetooth_off { CutterError::BluetoothOff } else { CutterError::NotFound }
    }
}

/// Look for cutters on USB and over Bluetooth. Bluetooth is asked only what it knows: it
/// isn't made to search. Tests never reach a real cutter: no USB, and Bluetooth only as a test
/// pretends (see [`bluetooth::pretend`]).
pub fn find_cutters() -> Search {
    let mut search = Search::default();
    #[cfg(test)]
    let usb: Result<Vec<UsbCutter>, CutterError> = Ok(Vec::new());
    #[cfg(not(test))]
    let usb = usb::find_cutters();
    match usb {
        Ok(found) => search.found.extend(found.into_iter().map(FoundCutter::Usb)),
        Err(e) => search.problems.push(e.to_string()),
    }
    match bluetooth::find(bluetooth::system().as_ref()) {
        Ok(survey) if survey.adapter && !survey.powered => search.bluetooth_off = true,
        Ok(survey) => {
            let mut cutters = survey.cutters;
            cutters.sort_by_key(|c| (!c.paired, !c.connected));
            search.found.extend(cutters.into_iter().map(FoundCutter::Bluetooth));
        }
        Err(e) => search.problems.push(e.to_string()),
    }
    search
}

/// Open the cutter a job uses (see [`Search::pick`]).
pub fn open(search: &Search, chosen: Option<&str>) -> Result<Box<dyn Transport>, CutterError> {
    match search.pick(chosen) {
        None => Err(search.nothing()),
        Some(FoundCutter::Usb(c)) => Ok(Box::new(UsbTransport::open(c)?)),
        Some(FoundCutter::Bluetooth(c)) => Ok(Box::new(BluetoothTransport::open(bluetooth::system(), c)?)),
    }
}

impl<T: Transport + ?Sized> Transport for &mut T {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
        (**self).write(data)
    }

    fn read(&mut self, timeout: Duration) -> Result<Vec<u8>, CutterError> {
        (**self).read(timeout)
    }

    fn model(&self) -> CutterModel {
        (**self).model()
    }

    fn description(&self) -> String {
        (**self).description()
    }
}

/// A transport that answers like a happy cutter and records what it was sent.
pub struct DryRunTransport {
    model: CutterModel,
    pending: Vec<u8>,
    pub sent: Vec<u8>,
    /// What it answers the tool query with.
    tools: Vec<u8>,
}

impl DryRunTransport {
    pub fn new() -> Self {
        Self { model: gpgl::MODELS[0], pending: Vec::new(), sent: Vec::new(), tools: b"2,0".to_vec() }
    }

    /// One that has the tools in it that the stages need, as far as the tool query can tell
    /// them: the AutoBlade in holder 1 unless they say otherwise.
    pub fn for_stages(stages: &[Stage]) -> Self {
        let mut codes = [2, 0];
        for s in stages {
            let code = match s.tool {
                tools::ToolKind::Blade if s.job.settings.autoblade => 2,
                k => k.codes().first().copied().unwrap_or(0),
            };
            if let Some(c) = codes.get_mut((s.job.settings.tool_holder.clamp(1, 2) - 1) as usize) {
                *c = code;
            }
        }
        let [one, two] = codes;
        Self { tools: format!("{one},{two}").into_bytes(), ..Self::new() }
    }

    fn reply_to(&mut self, data: &[u8]) {
        for cmd in data.split(|&b| b == ETX).filter(|c| !c.is_empty()) {
            let reply: Option<&[u8]> = match cmd {
                c if c == gpgl::CMD_STATUS => Some(b"0"),
                c if c == gpgl::CMD_TOOLS => Some(self.tools.as_slice()),
                b"FG" => Some(b"DRY RUN V0.00   "),
                b"TB71" | b"FA" => Some(b"    0,    0"),
                c if c.starts_with(b"TB123,") => Some(gpgl::REG_FOUND),
                _ => None,
            };
            if let Some(r) = reply {
                self.pending.extend_from_slice(r);
                self.pending.push(ETX);
            }
        }
    }
}

impl Default for DryRunTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for DryRunTransport {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
        self.sent.extend_from_slice(data);
        // Escape commands aren't ETX-terminated; answer them directly.
        if data == gpgl::CMD_STATUS || data == gpgl::CMD_TOOLS {
            let mut d = data.to_vec();
            d.push(ETX);
            self.reply_to(&d);
        } else {
            self.reply_to(data);
        }
        Ok(())
    }

    fn read(&mut self, _timeout: Duration) -> Result<Vec<u8>, CutterError> {
        Ok(std::mem::take(&mut self.pending))
    }

    fn model(&self) -> CutterModel {
        self.model
    }

    fn description(&self) -> String {
        "Dry run (no cutter)".into()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    Moving,
    Unloaded,
    Other(u8),
}

/// The cutter's identity, as shown in the status bar.
#[derive(Clone, Debug, PartialEq)]
pub struct CutterInfo {
    pub model: String,
    pub firmware: String,
    pub tools: String,
    pub connection: String,
}

/// A connected cutter: command/response handling over a transport.
pub struct Cameo<T: Transport> {
    t: T,
    buf: Vec<u8>,
}

impl<T: Transport> Cameo<T> {
    pub fn new(t: T) -> Self {
        Self { t, buf: Vec::new() }
    }

    pub fn into_transport(self) -> T {
        self.t
    }

    pub fn model(&self) -> CutterModel {
        self.t.model()
    }

    pub fn send(&mut self, cmds: &[String]) -> Result<(), CutterError> {
        self.t.write(&gpgl::encode(cmds))
    }

    /// One response, without its ETX.
    fn response(&mut self, timeout: Duration, what: &'static str) -> Result<Vec<u8>, CutterError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(i) = self.buf.iter().position(|&b| b == ETX) {
                let mut r: Vec<u8> = self.buf.drain(..=i).collect();
                r.pop();
                return Ok(r);
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(CutterError::Timeout(what));
            }
            let got = self.t.read((deadline - now).min(Duration::from_millis(500)))?;
            self.buf.extend(got);
        }
    }

    fn query(&mut self, cmd: &[u8], timeout: Duration, what: &'static str) -> Result<String, CutterError> {
        self.buf.clear();
        self.t.write(cmd)?;
        let r = self.response(timeout, what)?;
        Ok(String::from_utf8_lossy(&r).into_owned())
    }

    pub fn status(&mut self) -> Result<Status, CutterError> {
        let r = self.query(&gpgl::CMD_STATUS, Duration::from_secs(5), "reporting its status")?;
        Ok(match r.trim().as_bytes() {
            b"0" => Status::Ready,
            b"1" => Status::Moving,
            b"2" => Status::Unloaded,
            other => Status::Other(other.first().copied().unwrap_or(0)),
        })
    }

    /// Reset the cutter and read who it is.
    pub fn connect(&mut self) -> Result<CutterInfo, CutterError> {
        self.t.write(&gpgl::CMD_INIT)?;
        std::thread::sleep(Duration::from_millis(100));
        // Drop anything left over from an earlier session.
        let _ = self.t.read(Duration::from_millis(50))?;
        let firmware = self.query(b"FG\x03", Duration::from_secs(10), "reporting its firmware").map(|s| s.trim().to_owned())?;
        let model = self.model();
        let tools = if model.two_tool_holders {
            let raw = self.query(&gpgl::CMD_TOOLS, Duration::from_secs(2), "reporting its tools").unwrap_or_default();
            describe_tools(&raw)
        } else {
            String::new()
        };
        // Sent by the vendor software during start-up; the answers are calibration data we don't need.
        let _ = self.query(b"TB71\x03", Duration::from_secs(2), "starting up");
        let _ = self.query(b"FA\x03", Duration::from_secs(2), "starting up");
        Ok(CutterInfo { model: model.name.to_owned(), firmware, tools, connection: self.t.description() })
    }

    /// The code of the tool in each holder (see `gpgl::tool_name`); 255, the code for an error,
    /// where the answer can't be read.
    pub fn tool_codes(&mut self) -> Vec<u32> {
        let raw = self.query(&gpgl::CMD_TOOLS, Duration::from_secs(2), "reporting its tools").unwrap_or_default();
        raw.trim().split(',').map(|c| c.trim().parse().unwrap_or(255)).collect()
    }

    /// Poll until the cutter is idle with media loaded.
    pub fn wait_ready(&mut self, timeout: Duration, cancel: &AtomicBool, mut on_unloaded: impl FnMut()) -> Result<(), CutterError> {
        let deadline = Instant::now() + timeout;
        let mut told = false;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CutterError::Cancelled);
            }
            match self.status()? {
                Status::Ready => return Ok(()),
                Status::Unloaded if !told => {
                    on_unloaded();
                    told = true;
                }
                _ => {}
            }
            if Instant::now() >= deadline {
                return Err(if told { CutterError::NoMedia } else { CutterError::Timeout("finishing its last move") });
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Lift the tool and go home. Best effort: used after errors too.
    pub fn home(&mut self) -> Result<(), CutterError> {
        self.send(&gpgl::home_commands())
    }
}

/// "AutoBlade in tool 1" from the tool query's "2,0".
pub fn describe_tools(raw: &str) -> String {
    let names: Vec<String> = raw
        .trim()
        .split(',')
        .enumerate()
        .filter_map(|(i, code)| {
            let code: u32 = code.trim().parse().ok()?;
            (code != 0).then(|| format!("{} in tool {}", gpgl::tool_name(code), i + 1))
        })
        .collect();
    if names.is_empty() { "No tool".into() } else { names.join(", ") }
}

/// Everything needed to cut one sheet.
#[derive(Clone, Debug)]
pub struct CutJob {
    /// Page-coordinate paths (mm). With marks, converted to cutter coordinates by the job.
    pub paths: Vec<Path>,
    /// The registration marks to find before cutting. None for a test cut on blank paper: the
    /// paths are then measured from the paper's top-left corner, and the calibration (which is
    /// about where the printer puts things) doesn't apply.
    pub marks: Option<RegMarks>,
    pub settings: CutSettings,
}

/// A part of a job done with a tool and settings of its own: scoring the folds, say, before
/// cutting the shapes out.
#[derive(Clone, Debug)]
pub struct Stage {
    pub job: CutJob,
    /// What it does, as the progress tells it: "Scoring the folds".
    pub doing: String,
    /// What's in the tool holder its settings name.
    pub tool: tools::ToolKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    Connected(CutterInfo),
    LoadMedia,
    /// The next stage of a job in more than one: its number from 1, how many there are, and
    /// what it does.
    Stage {
        step: usize,
        steps: usize,
        doing: String,
    },
    Registering,
    /// The marks are found, and the job waits to be told to go on.
    MarksFound,
    /// Bytes sent so far, out of the total.
    Cutting(usize, usize),
    Finished,
}

/// Cut one sheet: set up the mat and blade, read the registration marks, cut, go home.
pub fn run_job<T: Transport>(transport: T, job: &CutJob, cancel: &AtomicBool, progress: impl FnMut(Progress)) -> Result<(), CutterError> {
    run_job_pausing(transport, job, cancel, None, progress)
}

/// [`run_job`], stopping once the marks are found until `go_on` is set, when it's given: time to
/// peel off a sticky note that covered a card beside a mark while the marks were read. The
/// carriage goes back to the start meanwhile, so the bottom of the sheet sits out in front.
pub fn run_job_pausing<T: Transport>(
    transport: T,
    job: &CutJob,
    cancel: &AtomicBool,
    go_on: Option<&AtomicBool>,
    progress: impl FnMut(Progress),
) -> Result<(), CutterError> {
    run_stages_pausing(transport, &[Stage { job: job.clone(), doing: String::new(), tool: tools::ToolKind::Blade }], cancel, go_on, progress)
}

/// Run the stages one after another without unloading the mat, each as a job of its own: set
/// up the mat and the tool, read the marks if there are any, go along the paths, go home.
/// Jobs back to back like this are how inkscape-silhouette's Multiple Actions
/// (silhouette_multi.py) cuts each colour with its own settings: a whole job for each.
pub fn run_stages<T: Transport>(transport: T, stages: &[Stage], cancel: &AtomicBool, progress: impl FnMut(Progress)) -> Result<(), CutterError> {
    run_stages_pausing(transport, stages, cancel, None, progress)
}

/// [`run_stages`], stopping the first time the marks are found until `go_on` is set, as
/// [`run_job_pausing`] does.
pub fn run_stages_pausing<T: Transport>(
    transport: T,
    stages: &[Stage],
    cancel: &AtomicBool,
    go_on: Option<&AtomicBool>,
    progress: impl FnMut(Progress),
) -> Result<(), CutterError> {
    run_stages_fitting(transport, stages, cancel, go_on, None, progress).map(|_| ())
}

/// The stage's paths as they're sent, in the cutter's coordinates when it reads marks.
fn stream(stage: &Stage) -> Result<Vec<u8>, CutterError> {
    let job = &stage.job;
    let paths = match &job.marks {
        Some(marks) => {
            crate::cutpaths::to_cutter_coords(&job.paths, marks, &job.settings.correction()).map_err(|e| CutterError::Io(e.to_string()))?
        }
        None => job.paths.clone(),
    };
    Ok(gpgl::encode(&gpgl::path_commands(&paths)))
}

/// [`run_stages_pausing`], for a test cut: with `fit` (the Blade settings, and the other
/// tools' force and speed), a stage that cuts is done with whichever cutting tool the cutter
/// says is in its holder, the blade, the Kraft blade or the rotary blade, with that tool's
/// settings from `fit`, rather than stopped because the Cut step names another. Returns the
/// tool it was cut with when that's the case.
pub fn run_stages_fitting<T: Transport>(
    transport: T,
    stages: &[Stage],
    cancel: &AtomicBool,
    go_on: Option<&AtomicBool>,
    fit: Option<&CutSettings>,
    mut progress: impl FnMut(Progress),
) -> Result<Option<tools::ToolKind>, CutterError> {
    let mut stages = stages.to_vec();
    // Every stage's paths first, so one that can't be cut stops the job before anything moves.
    let mut streams = stages.iter().map(stream).collect::<Result<Vec<_>, _>>()?;

    let mut c = Cameo::new(transport);
    let info = c.connect()?;
    progress(Progress::Connected(info));
    // With one holder, nothing could swap the pen or stylus for the blade between stages.
    let model = c.model();
    if !model.two_tool_holders && stages.iter().any(|s| s.tool != stages.first().map_or(s.tool, |f| f.tool)) {
        return Err(CutterError::OneHolder(model.name));
    }
    // The right tool in each holder, as far as the cutter can tell, before anything moves.
    let mut fitted = None;
    if model.two_tool_holders {
        let codes = c.tool_codes();
        for (stage, stream) in stages.iter_mut().zip(&mut streams) {
            let holder = stage.job.settings.tool_holder.clamp(1, 2);
            let Some(&code) = codes.get((holder - 1) as usize).filter(|&&code| stage.tool.is_wrong(code)) else { continue };
            match (fit, tools::cutting_tool(code)) {
                (Some(blade), Some(found)) if tools::ToolKind::CUTTERS.contains(&stage.tool) => {
                    let settings = CutSettings { tool_holder: holder, ..tools::cutting_settings(blade, found) };
                    *stage = Stage { job: CutJob { settings, ..stage.job.clone() }, tool: found, ..stage.clone() };
                    *stream = self::stream(stage)?;
                    fitted = Some(found);
                }
                _ => return Err(CutterError::WrongTool { holder, found: gpgl::tool_name(code), wanted: stage.tool.name() }),
            }
        }
    }
    let total: usize = streams.iter().map(Vec::len).sum();
    let stages = &stages;
    let result = (|| {
        let mut sent = 0;
        // Only the first time the marks are read: the sticky note is off after that.
        let mut go_on = go_on;
        for (i, (stage, stream)) in stages.iter().zip(&streams).enumerate() {
            let (job, s) = (&stage.job, &stage.job.settings);
            c.wait_ready(MEDIA_TIMEOUT, cancel, || progress(Progress::LoadMedia))?;
            if stages.len() > 1 {
                progress(Progress::Stage { step: i + 1, steps: stages.len(), doing: stage.doing.clone() });
            }
            c.send(&gpgl::mat_commands(s.mat, &model))?;
            // A stylus has a round point like a pen's, so it's set up as one.
            c.send(&if stage.tool.is_point() { gpgl::pen_commands(&model, s) } else { gpgl::tool_commands(&model, s) })?;

            if let Some(marks) = &job.marks {
                progress(Progress::Registering);
                c.buf.clear();
                c.send(&gpgl::registration_commands(marks))?;
                let reply = c.response(REGISTRATION_TIMEOUT, "looking for the registration marks").map_err(|e| match e {
                    CutterError::Timeout(_) => CutterError::MarksNotFound(String::new()),
                    e => e,
                })?;
                if reply != gpgl::REG_FOUND {
                    return Err(CutterError::MarksNotFound(format!("{:?}", String::from_utf8_lossy(&reply))));
                }
                if let Some(go_on) = go_on.take() {
                    c.send(&["M0,0".to_owned()])?;
                    progress(Progress::MarksFound);
                    while !go_on.load(Ordering::Relaxed) {
                        if cancel.load(Ordering::Relaxed) {
                            return Err(CutterError::Cancelled);
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }

            progress(Progress::Cutting(sent, total));
            for piece in gpgl::chunk(stream, CHUNK_BYTES) {
                if cancel.load(Ordering::Relaxed) {
                    return Err(CutterError::Cancelled);
                }
                c.t.write(piece)?;
                sent += piece.len();
                c.wait_ready(Duration::from_secs(120), cancel, || {})?;
                progress(Progress::Cutting(sent, total));
            }
            // Each stage ends at home like a job of its own, tool lifted, before the next.
            if i + 1 < stages.len() {
                c.home()?;
            }
        }
        Ok(())
    })();
    // Always lift the blade and park, whatever happened; a cut from the roll that went well
    // is fed out below the cut instead, to be cut off there.
    let homed = match (&result, stages.last().and_then(|s| s.job.settings.feed_out_mm)) {
        (Ok(()), Some(below)) => c.send(&gpgl::feed_out_commands(below)),
        _ => c.home(),
    };
    result?;
    homed?;
    progress(Progress::Finished);
    Ok(fitted)
}

/// A test cut's stage: done with the cutting tool the Cut step says is in the blade's holder
/// (the blade, unless it's the Kraft or rotary blade), with its settings from `blade`.
pub fn test_cut(job: CutJob, blade: &CutSettings) -> Stage {
    let tool = blade.tools.cutter;
    Stage { job: CutJob { settings: tools::cutting_settings(blade, tool), ..job }, doing: String::new(), tool }
}

/// A test kiss cut's stage: a small square from the corner of a spare piece, with the blade,
/// kiss-cut as `blade` says.
pub fn test_kiss_cut(blade: &CutSettings) -> Stage {
    let settings = blade.kissing();
    let paths = crate::cutpaths::test_kiss_paths(settings.passes, settings.overcut_mm);
    Stage { job: CutJob { paths, marks: None, settings }, doing: "Kiss-cutting".to_owned(), tool: tools::ToolKind::Blade }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutpaths::sheet_cut_paths;
    use crate::layout::{LayoutSettings, compute_layout};

    fn job() -> CutJob {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        CutJob { paths: sheet_cut_paths(&l, &[0, 1], 1, 1.0), marks: Some(l.marks), settings: CutSettings::default() }
    }

    struct Recorder(std::sync::Arc<std::sync::Mutex<DryRunTransport>>);

    impl Transport for Recorder {
        fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
            self.0.lock().unwrap().write(data)
        }
        fn read(&mut self, t: Duration) -> Result<Vec<u8>, CutterError> {
            self.0.lock().unwrap().read(t)
        }
        fn model(&self) -> CutterModel {
            gpgl::MODELS[0]
        }
        fn description(&self) -> String {
            "test".into()
        }
    }

    #[test]
    fn dry_run_job_sends_setup_registration_paths_and_home() {
        let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        let mut events = Vec::new();
        run_job(Recorder(shared.clone()), &job(), &AtomicBool::new(false), |p| events.push(p)).unwrap();
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        let pos = |needle: &str| sent.find(needle).unwrap_or_else(|| panic!("{needle} not sent"));
        assert!(pos("TG1") < pos("FX30,1"));
        assert!(pos("FX30,1") < pos("TB123,"));
        assert!(pos("TB123,") < pos("\x03M"));
        assert!(sent.ends_with("L0\x03\\0,0\x03M0,0\x03J0\x03FN0\x03TB50,0\x03"));
        assert!(matches!(events.first(), Some(Progress::Connected(i)) if i.tools == "AutoBlade in tool 1"));
        assert_eq!(events.last(), Some(&Progress::Finished));
    }

    #[test]
    fn a_cut_from_the_roll_is_fed_out_below_the_cut() {
        let settings = CutSettings { mat: gpgl::Mat::None, feed_out_mm: Some(812.5), ..CutSettings::default() };
        let job = CutJob { paths: vec![vec![(10.0, 10.0), (100.0, 812.5)]], marks: None, settings };
        let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        run_job(Recorder(shared.clone()), &job, &AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        // No mat, the material as long as a Cameo 5 feeds and as wide as it takes.
        assert!(sent.contains("TG0\x03FN0\x03TB50,0\x03\\0,0\x03Z60000,6604\x03"), "{sent:?}");
        assert!(sent.contains("\x03M200,200\x03D16250,2000\x03"));
        assert!(sent.ends_with("M16250,0\x03SO0\x03"), "fed out, not home: {sent:?}");
        assert!(!sent.contains("M0,0"));
        // Stopped part way, it goes home as ever.
        let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        run_job(Recorder(shared.clone()), &job, &AtomicBool::new(true), |_| {}).unwrap_err();
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        assert!(sent.ends_with("M0,0\x03J0\x03FN0\x03TB50,0\x03") && !sent.contains("SO0"));
    }

    #[test]
    fn a_test_cut_reads_no_marks_and_cuts_from_the_paper_corner() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let job = crate::project::test_cut_job(&l, &CutSettings { passes: 2, ..CutSettings::default() });
        let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        let mut events = Vec::new();
        run_job(Recorder(shared.clone()), &job, &AtomicBool::new(false), |p| events.push(p)).unwrap();
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        assert!(!sent.contains("TB123") && !sent.contains("TB99"), "no registration: {sent}");
        assert!(!events.contains(&Progress::Registering));
        assert_eq!(events.last(), Some(&Progress::Finished));
        // The outline starts at the middle of the card's top edge, 10 mm in from the corner, with
        // no calibration or mark origin applied: two passes, so two moves there.
        let inset = crate::cutpaths::TEST_CUT_INSET_MM;
        let start = format!("\x03M{},{}\x03", gpgl::units(inset), gpgl::units(inset + l.card.width / 2.0));
        assert_eq!(sent.matches(&start).count(), 2, "{start:?} in {sent}");
    }

    #[test]
    fn calibration_does_not_move_a_test_cut() {
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let moved = CutSettings { offset_x_mm: 1.5, offset_y_mm: -0.75, ..CutSettings::default() };
        let send = |s: &CutSettings| {
            let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
            run_job(Recorder(shared.clone()), &crate::project::test_cut_job(&l, s), &AtomicBool::new(false), |_| {}).unwrap();
            let recorded = shared.lock().unwrap();
            recorded.sent.clone()
        };
        assert_eq!(send(&moved), send(&CutSettings::default()));
    }

    #[test]
    fn a_job_can_wait_after_finding_the_marks() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;
        let shared = Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        let (go_on, cancel) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = {
            let (shared, go_on, cancel) = (shared.clone(), go_on.clone(), cancel.clone());
            std::thread::spawn(move || run_job_pausing(Recorder(shared), &job(), &cancel, Some(&go_on), |p| tx.send(p).unwrap()))
        };
        let wait = std::time::Duration::from_secs(10);
        while rx.recv_timeout(wait).unwrap() != Progress::MarksFound {}
        std::thread::sleep(std::time::Duration::from_millis(100));
        {
            let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
            assert!(sent.ends_with("\x03M0,0\x03") && sent.contains("TB123,"), "back to the start after the marks: {sent:?}");
            assert!(!sent.contains("\x03D"), "nothing cut while it waits");
        }
        go_on.store(true, Ordering::Relaxed);
        worker.join().unwrap().unwrap();
        assert!(String::from_utf8_lossy(&shared.lock().unwrap().sent).contains("\x03D"));
        assert_eq!(rx.try_iter().last(), Some(Progress::Finished));

        // Stopped while it waits: nothing is cut, and the blade still parks.
        let shared = Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        let (go_on, cancel) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = {
            let (shared, go_on, cancel) = (shared.clone(), go_on.clone(), cancel.clone());
            std::thread::spawn(move || run_job_pausing(Recorder(shared), &job(), &cancel, Some(&go_on), |p| tx.send(p).unwrap()))
        };
        while rx.recv_timeout(wait).unwrap() != Progress::MarksFound {}
        cancel.store(true, Ordering::Relaxed);
        assert!(matches!(worker.join().unwrap(), Err(CutterError::Cancelled)));
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        assert!(!sent.contains("\x03D") && sent.ends_with("TB50,0\x03"));

        // A job in stages, each finding the marks: it waits the first time only.
        let stages = [
            Stage { job: job(), doing: "Kiss-cutting".into(), tool: tools::ToolKind::Blade },
            Stage { job: job(), doing: "Cutting the sheet out".into(), tool: tools::ToolKind::Blade },
        ];
        let go_on = AtomicBool::new(true);
        let mut t = DryRunTransport::new();
        let mut events = Vec::new();
        run_stages_pausing(&mut t, &stages, &AtomicBool::new(false), Some(&go_on), |p| events.push(p)).unwrap();
        assert_eq!(events.iter().filter(|p| **p == Progress::MarksFound).count(), 1, "{events:?}");
        assert_eq!(String::from_utf8_lossy(&t.sent).matches("TB123,").count(), 2, "the marks are read for each");
    }

    #[test]
    fn a_cutter_with_one_holder_wont_draw_and_cut_in_one_go() {
        let stage = |tool| Stage { job: job(), doing: String::new(), tool };
        let portrait = || DryRunTransport { model: gpgl::model_for_usb(gpgl::GRAPHTEC_VENDOR_ID, 0x113f).unwrap(), ..DryRunTransport::new() };
        let mut t = portrait();
        let err = run_stages(&mut t, &[stage(tools::ToolKind::Pen), stage(tools::ToolKind::Blade)], &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(matches!(err, CutterError::OneHolder("Portrait 4")), "{err:?}");
        assert!(err.to_string().starts_with("The Portrait 4 holds one tool at a time"), "{err}");
        assert!(!String::from_utf8_lossy(&t.sent).contains("FX"), "nothing set up");
        // One tool alone is fine, and two holders take both.
        run_stages(portrait(), &[stage(tools::ToolKind::Pen)], &AtomicBool::new(false), |_| {}).unwrap();
        let pen_in_2 =
            Stage { job: CutJob { settings: CutSettings { tool_holder: 2, ..CutSettings::default() }, ..job() }, ..stage(tools::ToolKind::Pen) };
        run_stages(DryRunTransport::new(), &[pen_in_2, stage(tools::ToolKind::Blade)], &AtomicBool::new(false), |_| {}).unwrap();
    }

    #[test]
    fn the_wrong_tool_in_a_holder_stops_the_job_before_anything_moves() {
        let pen = Stage {
            job: CutJob { settings: CutSettings { tool_holder: 2, ..CutSettings::default() }, ..job() },
            doing: String::new(),
            tool: tools::ToolKind::Pen,
        };
        let blade = Stage { job: job(), doing: String::new(), tool: tools::ToolKind::Blade };
        let run = |answer: &'static [u8], stages: &[Stage]| {
            let mut t = DryRunTransport { tools: answer.to_vec(), ..DryRunTransport::new() };
            let r = run_stages(&mut t, stages, &AtomicBool::new(false), |_| {});
            (r, String::from_utf8_lossy(&t.sent).into_owned())
        };
        // The pen and the AutoBlade where they should be; or the pen in an adapter, which the
        // cutter can't see.
        assert!(run(b"2,7", &[pen.clone(), blade.clone()]).0.is_ok());
        assert!(run(b"2,0", &[pen.clone(), blade.clone()]).0.is_ok());
        // An AutoBlade where the pen should be would cut.
        let (r, sent) = run(b"2,2", &[pen.clone(), blade.clone()]);
        let err = r.unwrap_err();
        assert!(matches!(err, CutterError::WrongTool { holder: 2, found: "AutoBlade", wanted: "pen" }), "{err:?}");
        assert_eq!(
            err.to_string(),
            "Tool holder 2 has the AutoBlade in it, where the job needs the pen. Put the pen in, or change what the Cut step says is in each holder, and start again."
        );
        assert!(!sent.contains("FX"), "nothing set up: {sent}");
        // A card job with the pen in the blade's holder.
        assert!(matches!(run(b"7,0", &[blade]).0, Err(CutterError::WrongTool { holder: 1, found: "pen", wanted: "blade" })));
    }

    #[test]
    fn a_test_cut_is_cut_with_whichever_blade_is_in_the_holder() {
        use tools::ToolKind;
        let l = compute_layout(&LayoutSettings::default()).unwrap();
        let blade = CutSettings { tool_holder: 2, ..CutSettings::default() };
        let stage = test_cut(crate::project::test_cut_job(&l, &blade), &blade);
        assert_eq!(stage.tool, ToolKind::Blade);
        let run = |answer: &'static [u8], fit: Option<&CutSettings>| {
            let mut t = DryRunTransport { tools: answer.to_vec(), ..DryRunTransport::new() };
            let r = run_stages_fitting(&mut t, std::slice::from_ref(&stage), &AtomicBool::new(false), None, fit, |_| {});
            (r, String::from_utf8_lossy(&t.sent).into_owned())
        };
        // The Kraft blade in holder 2 stops a job that needs the blade there; a test cut is cut
        // with it, at its own force and speed.
        let (r, sent) = run(b"2,4", None);
        assert!(matches!(r, Err(CutterError::WrongTool { holder: 2, found: "kraft blade", wanted: "blade" })), "{r:?}");
        assert!(!sent.contains("FX"), "nothing set up");
        let (force, speed) = blade.tools.force_speed(ToolKind::Kraft).unwrap();
        let (r, sent) = run(b"2,4", Some(&blade));
        assert_eq!(r.unwrap(), Some(ToolKind::Kraft));
        assert!(sent.contains(&format!("\x03FX{force},2\x03")) && sent.contains(&format!("\x03!{speed},2\x03")), "{sent:?}");
        assert!(sent.contains("FC18,1,2") && sent.contains("\x03D"), "with the blade's offset, and cut: {sent:?}");
        // The rotary blade, which the cutter turns itself: no offset.
        let (r, sent) = run(b"2,5", Some(&blade));
        assert_eq!(r.unwrap(), Some(ToolKind::Rotary));
        assert!(!sent.contains("FC18,") && sent.contains("\x03D"), "{sent:?}");
        // The blade it was set for is cut with as ever; the pen is no blade, and still stops it.
        assert_eq!(run(b"2,2", Some(&blade)).0.unwrap(), None);
        let (r, _) = run(b"2,7", Some(&blade));
        assert!(matches!(r, Err(CutterError::WrongTool { holder: 2, found: "pen", wanted: "blade" })), "{r:?}");
        assert!(
            tools::fitted(ToolKind::Kraft, &blade, 2)
                .starts_with("Tool holder 2 has the kraft blade in it, so the test cut was cut with that, at force 33")
        );
    }

    #[test]
    fn a_test_kiss_cut_is_a_small_square_with_the_kiss_settings() {
        let blade = CutSettings { kiss: gpgl::Kiss { force: 9, speed: 4, depth: 2, passes: 1 }, ..CutSettings::default() };
        let stage = test_kiss_cut(&blade);
        assert_eq!((stage.tool, stage.job.marks), (tools::ToolKind::Blade, None));
        let b = &stage.job.settings;
        assert_eq!((b.force, b.speed, b.depth, b.passes, b.blade_offset_mm), (9, 4, 2, 1, blade.blade_offset_mm));
        assert_eq!(stage.job.paths.len(), 1);
        let (xs, ys): (Vec<f64>, Vec<f64>) = stage.job.paths[0].iter().copied().unzip();
        let (x0, x1) = (xs.iter().copied().fold(f64::MAX, f64::min), xs.iter().copied().fold(f64::MIN, f64::max));
        let y0 = ys.iter().copied().fold(f64::MAX, f64::min);
        assert!((x0 - 10.0).abs() < 0.01 && (y0 - 10.0).abs() < 0.01 && (x1 - 35.0).abs() < 0.01, "{x0} {y0} {x1}");
        let mut t = DryRunTransport::for_stages(std::slice::from_ref(&stage));
        run_stages(&mut t, std::slice::from_ref(&stage), &AtomicBool::new(false), |_| {}).unwrap();
        let sent = String::from_utf8_lossy(&t.sent).into_owned();
        assert!(sent.contains("FX9,1") && sent.contains("!4,1") && sent.contains("TF2,1"), "{sent:?}");
    }

    #[test]
    fn cancelling_still_parks_the_blade() {
        let shared = std::sync::Arc::new(std::sync::Mutex::new(DryRunTransport::new()));
        let err = run_job(Recorder(shared.clone()), &job(), &AtomicBool::new(true), |_| {}).unwrap_err();
        assert!(matches!(err, CutterError::Cancelled));
        let sent = String::from_utf8_lossy(&shared.lock().unwrap().sent).into_owned();
        assert!(sent.ends_with("TB50,0\x03") && !sent.contains("TB123"));
    }

    #[test]
    fn missing_marks_are_reported() {
        struct NoMarks(DryRunTransport);
        impl Transport for NoMarks {
            fn write(&mut self, d: &[u8]) -> Result<(), CutterError> {
                self.0.write(d)?;
                if d.windows(6).any(|w| w == b"TB123,") {
                    self.0.pending = b"    1\x03".to_vec();
                }
                Ok(())
            }
            fn read(&mut self, t: Duration) -> Result<Vec<u8>, CutterError> {
                self.0.read(t)
            }
            fn model(&self) -> CutterModel {
                self.0.model()
            }
            fn description(&self) -> String {
                "test".into()
            }
        }
        let err = run_job(NoMarks(DryRunTransport::new()), &job(), &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(matches!(err, CutterError::MarksNotFound(_)), "{err}");
    }

    #[test]
    fn tools_are_named() {
        assert_eq!(describe_tools("2,7"), "AutoBlade in tool 1, pen in tool 2");
        assert_eq!(describe_tools(""), "No tool");
    }
}
