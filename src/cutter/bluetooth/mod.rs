//! Cutters on Bluetooth LE: found through the system's Bluetooth service (BlueZ), then spoken
//! to over the cutter's own GATT service, on its ATT channel.
//!
//! The service, its three characteristics and the handshake follow the protocol notes of
//! inkscape-silhouette's Bluetooth LE transport (`silhouette/BLETransport.py`), which were
//! cross-checked against bob-takuya/cameo-cut. Commands go to the write characteristic in
//! 20-byte pieces, each written with a response; answers come back from the read
//! characteristic, each ended by ETX; the control characteristic tells of the carriage
//! moving, which isn't an answer.
//!
//! The app never pairs, unpairs, removes or trusts a device, and changes no Bluetooth
//! setting: the cutter is paired in the system's Bluetooth settings. While BlueZ holds a
//! connection to the cutter it holds the cutter's ATT channel too, so the app asks BlueZ to
//! let go of it first, and to connect it again once the app is done.

pub mod att;
// Tests never reach the real Bluetooth service: only its survey of D-Bus objects is tested.
#[cfg_attr(test, allow(dead_code))]
mod bluez;
#[cfg(test)]
pub mod fake;

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::gpgl::{self, CutterModel, ETX};
use super::{CutterError, Transport};
use att::{AttError, Characteristic, Gatt, Link, LinkError};

/// The cutter's own service.
pub const SERVICE: u128 = 0xe208_8282_4fde_42f9_bb22_6ec3_c7ed_8f91;
/// Commands are written here.
pub const WRITE: u128 = 0x6d92_661d_f429_4d67_929b_28e7_a978_0912;
/// Answers come from here, each ended by ETX.
pub const READ: u128 = 0x8dcf_199a_30e7_4bd4_beb6_beb5_7dca_866c;
/// Short events, "1\x03" as the carriage starts moving and "0\x03" as it stops: not answers.
pub const CONTROL: u128 = 0x6149_0654_b5b4_458c_a867_9e15_bc14_71e0;

/// Commands go in pieces of this many bytes, each written with a response.
pub const PIECE: usize = 20;
/// The ATT error "Unlikely Error", the cutter's answer to a write while it's busy.
pub const BUSY: u8 = 0x0e;
/// How many times a busy write is tried again, waiting 0.1 s, then 0.2 s, then 0.4 s.
pub const BUSY_RETRIES: u32 = 3;
pub const FIRST_WAIT: Duration = Duration::from_millis(100);
/// How long the cutter is given to settle after the handshake.
pub const SETTLE: Duration = Duration::from_secs(1);
/// How long the cutter's answer to the version query may take, when its name doesn't say
/// which model it is.
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// A cutter the system's Bluetooth service knows: paired, or seen nearby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BluetoothCutter {
    /// BlueZ's object for it, such as /org/bluez/hci0/dev_C7_4E_2A_91_5D_08.
    pub path: String,
    pub address: String,
    /// Its address is a random one, as a Bluetooth LE device's usually is, not a public one.
    pub random_address: bool,
    /// Its name, as the system's Bluetooth settings show it: "CAMEO 5 ALPHA-3F09A2E".
    pub name: String,
    /// The model its name says it is, if it says.
    pub model: Option<CutterModel>,
    pub paired: bool,
    /// The system's Bluetooth service has a connection to it.
    pub connected: bool,
}

/// What the system's Bluetooth service says: its adapter, and the cutters it knows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Survey {
    /// There's a Bluetooth adapter.
    pub adapter: bool,
    /// And it's switched on.
    pub powered: bool,
    pub cutters: Vec<BluetoothCutter>,
}

/// Why the cutter's channel didn't open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// It didn't answer: switched off, or too far away.
    OutOfRange,
    /// Something else has its channel.
    Busy,
    /// It turned down this computer's pairing.
    PairingLost,
    /// Bluetooth is off.
    Off,
    Other(String),
}

/// The system's Bluetooth: BlueZ, or a pretend one in tests.
pub trait System: Send + Sync {
    fn survey(&self) -> Result<Survey, String>;
    /// Ask the Bluetooth service to let go of its own connection to the cutter.
    fn disconnect(&self, cutter: &BluetoothCutter) -> Result<(), String>;
    /// Ask it to connect the cutter again, as it was before. Best effort, and it doesn't wait
    /// for the connection, so an error is said without waiting for one that can't be made.
    fn reconnect(&self, cutter: &BluetoothCutter);
    /// Open the cutter's ATT channel.
    fn open(&self, cutter: &BluetoothCutter) -> Result<Box<dyn Link>, OpenError>;
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

#[cfg(test)]
thread_local! {
    static PRETEND: std::cell::RefCell<Option<Arc<dyn System>>> = const { std::cell::RefCell::new(None) };
}

/// The system's Bluetooth. In tests, none unless a test pretends there is (see
/// [`pretend`]), so they never touch a real adapter.
pub fn system() -> Arc<dyn System> {
    #[cfg(test)]
    {
        PRETEND.with(|p| p.borrow().clone()).unwrap_or_else(|| Arc::new(fake::FakeSystem::none()))
    }
    #[cfg(not(test))]
    {
        bluez::shared()
    }
}

/// Run `f` with `system` as this thread's Bluetooth.
#[cfg(test)]
pub fn pretend<R>(system: Arc<dyn System>, f: impl FnOnce() -> R) -> R {
    PRETEND.with(|p| *p.borrow_mut() = Some(system));
    let r = f();
    PRETEND.with(|p| *p.borrow_mut() = None);
    r
}

/// Whether a device the Bluetooth service knows is a cutter: it has the cutter's service, or
/// a cutter's name.
pub fn is_cutter(name: &str, uuids: &[String]) -> bool {
    let service = format!("{SERVICE:032x}");
    uuids.iter().any(|u| u.replace('-', "").eq_ignore_ascii_case(&service)) || gpgl::looks_like_cutter(name)
}

/// The cutters the system knows, or why it can't say.
pub fn find(system: &dyn System) -> Result<Survey, CutterError> {
    system.survey().map_err(CutterError::Bluetooth)
}

/// Where the transport's characteristics are.
#[derive(Clone, Copy, Debug)]
struct Handles {
    write: u16,
    read: u16,
    control: u16,
}

/// The cutter's command stream over Bluetooth LE.
pub struct BluetoothTransport {
    /// Taken when it's dropped, to close the channel before BlueZ connects again.
    gatt: Option<Gatt<Box<dyn Link>>>,
    handles: Handles,
    /// What's come from the read characteristic and not been read.
    replies: Vec<u8>,
    /// The control characteristic's events, kept apart from the answers.
    pub events: Vec<Vec<u8>>,
    model: CutterModel,
    name: String,
    system: Arc<dyn System>,
    /// The cutter as it was, to connect again when done, if BlueZ had it connected.
    restore: Option<BluetoothCutter>,
}

impl std::fmt::Debug for BluetoothTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BluetoothTransport").field("name", &self.name).field("model", &self.model.name).finish_non_exhaustive()
    }
}

impl BluetoothTransport {
    /// Connect to a paired cutter and shake hands with it.
    pub fn open(system: Arc<dyn System>, cutter: &BluetoothCutter) -> Result<Self, CutterError> {
        let survey = find(system.as_ref())?;
        if !survey.adapter {
            return Err(CutterError::Bluetooth("there's no Bluetooth adapter".into()));
        }
        if !survey.powered {
            return Err(CutterError::BluetoothOff);
        }
        // As it is now.
        let Some(now) = survey.cutters.iter().find(|c| c.address == cutter.address).cloned() else {
            return Err(CutterError::OutOfRange(cutter.name.clone()));
        };
        if !now.paired {
            return Err(CutterError::NotPaired(now.name));
        }
        if now.connected {
            system.disconnect(&now).map_err(CutterError::Bluetooth)?;
        }
        let restore = now.connected.then(|| now.clone());
        let link = match system.open(&now) {
            Ok(link) => link,
            Err(e) => {
                if let Some(c) = &restore {
                    system.reconnect(c);
                }
                return Err(match e {
                    OpenError::OutOfRange => CutterError::OutOfRange(now.name),
                    OpenError::Busy => CutterError::Busy(format!("over Bluetooth, {}", now.name)),
                    OpenError::PairingLost => CutterError::PairingLost(now.name),
                    OpenError::Off => CutterError::BluetoothOff,
                    OpenError::Other(d) => CutterError::Bluetooth(d),
                });
            }
        };
        let mut t = BluetoothTransport {
            gatt: Some(Gatt::new(link)),
            handles: Handles { write: 0, read: 0, control: 0 },
            replies: Vec::new(),
            events: Vec::new(),
            model: now.model.unwrap_or(gpgl::MODELS[0]),
            name: now.name.clone(),
            system,
            restore,
        };
        t.handshake()?;
        if now.model.is_none() {
            t.model = t.ask_model()?;
        }
        Ok(t)
    }

    fn gatt(&mut self) -> Result<&mut Gatt<Box<dyn Link>>, CutterError> {
        self.gatt.as_mut().ok_or_else(|| CutterError::Disconnected(self.name.clone()))
    }

    fn lost(&self, e: AttError, what: &'static str) -> CutterError {
        match e {
            AttError::Link(LinkError::Dropped) => CutterError::Disconnected(self.name.clone()),
            AttError::Link(LinkError::Other(d)) => CutterError::Io(d),
            AttError::NoAnswer => CutterError::Timeout(what),
            AttError::Refused(BUSY) => CutterError::Io("it stayed busy and wouldn't take the commands".into()),
            AttError::Refused(code) => CutterError::Io(format!("it turned down a Bluetooth write (ATT error {code:#04x})")),
            AttError::Garbled => CutterError::Io("it answered in a way that isn't Bluetooth's".into()),
        }
    }

    /// Find the service and its characteristics, subscribe to the control and read
    /// characteristics, send each of the three the reset, and give the cutter time to settle.
    fn handshake(&mut self) -> Result<(), CutterError> {
        let name = self.name.clone();
        let not_a_cutter = || CutterError::Unknown(format!("{name}, which doesn't have the cutter's Bluetooth service"));
        let Some((first, last)) = self.gatt()?.find_service(SERVICE).map_err(|e| self.lost_now(e))? else { return Err(not_a_cutter()) };
        let chars = self.gatt()?.characteristics(first, last).map_err(|e| self.lost_now(e))?;
        let pick = |uuid| chars.iter().position(|c: &Characteristic| c.uuid == uuid);
        let (Some(w), Some(r), Some(c)) = (pick(WRITE), pick(READ), pick(CONTROL)) else { return Err(not_a_cutter()) };
        let at = |i: usize| chars.get(i).copied();
        let (Some(write), Some(read), Some(control)) = (at(w), at(r), at(c)) else { return Err(not_a_cutter()) };
        // A characteristic's descriptors run from after its value to before the next one.
        let end = |i: usize| chars.get(i + 1).map_or(last, |n| n.decl.saturating_sub(1));
        self.handles = Handles { write: write.value, read: read.value, control: control.value };
        for (ch, end) in [(control, end(c)), (read, end(r))] {
            let config = self.gatt()?.client_config(ch.value + 1, end).map_err(|e| self.lost_now(e))?.ok_or_else(not_a_cutter)?;
            // Notifications where it has them, indications otherwise.
            let on: u16 = if ch.properties & att::PROP_NOTIFY != 0 { 0x0001 } else { 0x0002 };
            self.write_value(config, &on.to_le_bytes(), "connecting")?;
        }
        for handle in [control.value, read.value, write.value] {
            self.write_value(handle, &gpgl::CMD_INIT, "connecting")?;
        }
        self.system.sleep(SETTLE);
        // Whatever it said while it settled isn't an answer to anything.
        while self.gatt()?.next_value(Duration::ZERO).map_err(|e| self.lost_now(e))?.is_some() {}
        self.replies.clear();
        Ok(())
    }

    fn lost_now(&self, e: AttError) -> CutterError {
        self.lost(e, "connecting")
    }

    /// Write a value, trying again while the cutter says it's busy.
    fn write_value(&mut self, handle: u16, value: &[u8], what: &'static str) -> Result<(), CutterError> {
        let mut wait = FIRST_WAIT;
        let mut tries = 0;
        loop {
            match self.gatt()?.write(handle, value) {
                Ok(()) => return Ok(()),
                Err(AttError::Refused(BUSY)) if tries < BUSY_RETRIES => {
                    self.system.sleep(wait);
                    wait *= 2;
                    tries += 1;
                }
                Err(e) => return Err(self.lost(e, what)),
            }
        }
    }

    /// The model, from the cutter's answer to the version query, for a cutter whose name
    /// doesn't say.
    fn ask_model(&mut self) -> Result<CutterModel, CutterError> {
        self.write(b"FG\x03")?;
        let deadline = Instant::now() + VERSION_TIMEOUT;
        let mut answer = Vec::new();
        while !answer.contains(&ETX) && Instant::now() < deadline {
            answer.extend(self.read(deadline.saturating_duration_since(Instant::now()))?);
        }
        let answer = String::from_utf8_lossy(&answer).trim_end_matches(char::from(ETX)).trim().to_owned();
        gpgl::model_for_bluetooth(&answer)
            .ok_or_else(|| CutterError::Unknown(if answer.is_empty() { self.name.clone() } else { format!("{} ({answer})", self.name) }))
    }
}

impl Transport for BluetoothTransport {
    fn write(&mut self, data: &[u8]) -> Result<(), CutterError> {
        for piece in data.chunks(PIECE) {
            self.write_value(self.handles.write, piece, "taking the commands")?;
        }
        Ok(())
    }

    /// The answers that have come, up to the end of the last whole one, waiting up to
    /// `timeout` for one to end; what's come of one so far if none has.
    fn read(&mut self, timeout: Duration) -> Result<Vec<u8>, CutterError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(end) = self.replies.iter().rposition(|&b| b == ETX) {
                return Ok(self.replies.drain(..=end).collect());
            }
            let left = deadline.saturating_duration_since(Instant::now());
            let got = self.gatt()?.next_value(left).map_err(|e| self.lost(e, "answering"))?;
            match got {
                Some((handle, value)) if handle == self.handles.read => self.replies.extend(value),
                Some((handle, value)) if handle == self.handles.control => self.events.push(value),
                Some(_) => {}
                None => return Ok(std::mem::take(&mut self.replies)),
            }
        }
    }

    fn model(&self) -> CutterModel {
        self.model
    }

    fn description(&self) -> String {
        format!("Bluetooth: {}", self.name)
    }
}

impl Drop for BluetoothTransport {
    fn drop(&mut self) {
        // Close the channel first: BlueZ can't connect while it's open.
        drop(self.gatt.take());
        if let Some(c) = self.restore.take() {
            self.system.reconnect(&c);
        }
    }
}

#[cfg(test)]
mod tests;
