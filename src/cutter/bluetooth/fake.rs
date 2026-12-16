//! A pretend Bluetooth cutter for tests, with no Bluetooth: its GATT service laid out as a
//! Cameo 5 Alpha's is, answering the queries the app makes, and able to be busy, chatty or
//! gone. And a pretend system's Bluetooth to find it with.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::att::{self, Link, LinkError};
use super::{BluetoothCutter, OpenError, Survey, System};
use crate::cutter::gpgl::{self, ESC, ETX};

pub const CONTROL_VALUE: u16 = 0x17;
pub const CONTROL_CONFIG: u16 = 0x18;
pub const READ_VALUE: u16 = 0x1a;
pub const READ_CONFIG: u16 = 0x1b;
pub const WRITE_VALUE: u16 = 0x1d;

/// The services, as (first handle, last handle, UUID).
const SERVICES: [(u16, u16, u128); 4] =
    [(0x01, 0x0b, att::uuid16(0x1800)), (0x0c, 0x0f, att::uuid16(0x1801)), (0x10, 0x14, att::uuid16(0x180a)), (0x15, 0x1d, super::SERVICE)];

/// The characteristics, as (declaration, properties, value, UUID).
const CHARACTERISTICS: [(u16, u8, u16, u128); 5] = [
    (0x02, 0x0a, 0x03, att::uuid16(0x2a00)),
    (0x0d, 0x12, 0x0e, att::uuid16(0x2a05)),
    (0x16, 0x28, CONTROL_VALUE, super::CONTROL),
    (0x19, 0x28, READ_VALUE, super::READ),
    (0x1c, 0x08, WRITE_VALUE, super::WRITE),
];

const CONFIGS: [u16; 3] = [0x0f, CONTROL_CONFIG, READ_CONFIG];

/// The 16-bit form of a UUID on the Bluetooth base UUID.
fn short(uuid: u128) -> Option<u16> {
    (uuid & !(0xffff_u128 << 96) == att::uuid16(0)).then_some((uuid >> 96) as u16)
}

/// A UUID as an answer carries it: 2 bytes when it has a 16-bit form, 16 otherwise.
fn uuid_as_sent(uuid: u128) -> Vec<u8> {
    match short(uuid) {
        Some(s) => s.to_le_bytes().to_vec(),
        None => att::uuid_bytes(uuid).to_vec(),
    }
}

/// What the pretend cutter has been sent, and how it behaves.
#[derive(Debug)]
pub struct State {
    /// Every write it took, in order: the handle and the value.
    pub writes: Vec<(u16, Vec<u8>)>,
    /// The command stream: everything written to the write characteristic.
    pub commands: Vec<u8>,
    /// Writes to the write characteristic to answer "busy" before taking one.
    pub busy: u32,
    /// Busy answers given.
    pub refused: u32,
    /// The connection drops once this many pieces of commands have been taken.
    pub drop_after: Option<usize>,
    pub dropped: bool,
    /// Tell of the carriage moving on the control characteristic round each answer.
    pub chatty: bool,
    /// Its answer to the version query.
    pub version: String,
    /// Its answer to the tool query.
    pub tools: String,
    /// Answers in pieces as small as this.
    pub piece: usize,
    out: VecDeque<Vec<u8>>,
    indications: VecDeque<Vec<u8>>,
    unconfirmed: bool,
    partial: Vec<u8>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            writes: Vec::new(),
            commands: Vec::new(),
            busy: 0,
            refused: 0,
            drop_after: None,
            dropped: false,
            chatty: false,
            version: "CAMEO 5 ALPHA V1.02    ".into(),
            tools: "2,0".into(),
            piece: usize::from(att::DEFAULT_MTU) - 3,
            out: VecDeque::new(),
            indications: VecDeque::new(),
            unconfirmed: false,
            partial: Vec::new(),
        }
    }
}

impl State {
    /// The writes to one handle.
    pub fn written_to(&self, handle: u16) -> Vec<Vec<u8>> {
        self.writes.iter().filter(|(h, _)| *h == handle).map(|(_, v)| v.clone()).collect()
    }

    fn indicate(&mut self, handle: u16, value: &[u8]) {
        for piece in value.chunks(self.piece.max(1)) {
            let mut pdu = vec![att::INDICATION];
            pdu.extend_from_slice(&handle.to_le_bytes());
            pdu.extend_from_slice(piece);
            self.indications.push_back(pdu);
        }
    }

    fn answer(&mut self, reply: &[u8]) {
        if self.chatty {
            self.indicate(CONTROL_VALUE, b"1\x03");
        }
        let mut r = reply.to_vec();
        r.push(ETX);
        self.indicate(READ_VALUE, &r);
        if self.chatty {
            self.indicate(CONTROL_VALUE, b"0\x03");
        }
    }

    /// Answer whole commands as they arrive, as a happy cutter does.
    fn take_commands(&mut self) {
        loop {
            match self.partial.as_slice() {
                [ESC, code, ..] => {
                    let code = *code;
                    self.partial.drain(..2);
                    match [ESC, code] {
                        c if c == gpgl::CMD_STATUS => self.answer(b"0"),
                        c if c == gpgl::CMD_TOOLS => {
                            let tools = self.tools.clone().into_bytes();
                            self.answer(&tools);
                        }
                        _ => {}
                    }
                }
                rest => {
                    let Some(end) = rest.iter().position(|&b| b == ETX) else { return };
                    let cmd: Vec<u8> = self.partial.drain(..=end).collect();
                    match cmd.get(..cmd.len() - 1).unwrap_or_default() {
                        b"FG" => {
                            let v = self.version.clone().into_bytes();
                            self.answer(&v);
                        }
                        b"TB71" | b"FA" => self.answer(b"    0,    0"),
                        c if c.starts_with(b"TB123,") => self.answer(gpgl::REG_FOUND),
                        _ => {}
                    }
                }
            }
        }
    }

    fn error(&mut self, op: u8, handle: u16, code: u8) {
        let [lo, hi] = handle.to_le_bytes();
        self.out.push_back(vec![att::ERROR_RSP, op, lo, hi, code]);
    }

    fn handle_request(&mut self, pdu: &[u8]) {
        let u16_at = |at: usize| u16::from_le_bytes([pdu.get(at).copied().unwrap_or(0), pdu.get(at + 1).copied().unwrap_or(0)]);
        let Some(&op) = pdu.first() else { return };
        match op {
            att::MTU_REQ => self.out.push_back(vec![att::MTU_RSP, 0xf7, 0x00]),
            att::READ_BY_GROUP_REQ => {
                let start = u16_at(1);
                let found: Vec<_> = SERVICES.iter().filter(|s| s.0 >= start).collect();
                let Some(first) = found.first() else { return self.error(op, start, att::ATTRIBUTE_NOT_FOUND) };
                let len = if short(first.2).is_some() { 6 } else { 20 };
                let mut rsp = vec![att::READ_BY_GROUP_RSP, len as u8];
                for s in found.iter().take_while(|s| short(s.2).is_some() == short(first.2).is_some()).take((23 - 2) / len) {
                    rsp.extend_from_slice(&s.0.to_le_bytes());
                    rsp.extend_from_slice(&s.1.to_le_bytes());
                    rsp.extend_from_slice(&uuid_as_sent(s.2));
                }
                self.out.push_back(rsp);
            }
            att::READ_BY_TYPE_REQ => {
                let (start, end) = (u16_at(1), u16_at(3));
                let found: Vec<_> = CHARACTERISTICS.iter().filter(|c| (start..=end).contains(&c.0)).collect();
                let Some(first) = found.first() else { return self.error(op, start, att::ATTRIBUTE_NOT_FOUND) };
                let len = if short(first.3).is_some() { 7 } else { 21 };
                let mut rsp = vec![att::READ_BY_TYPE_RSP, len as u8];
                for c in found.iter().take_while(|c| short(c.3).is_some() == short(first.3).is_some()).take((23 - 2) / len) {
                    rsp.extend_from_slice(&c.0.to_le_bytes());
                    rsp.push(c.1);
                    rsp.extend_from_slice(&c.2.to_le_bytes());
                    rsp.extend_from_slice(&uuid_as_sent(c.3));
                }
                self.out.push_back(rsp);
            }
            att::FIND_INFO_REQ => {
                let (start, end) = (u16_at(1), u16_at(3));
                let found: Vec<u16> = CONFIGS.iter().copied().filter(|h| (start..=end).contains(h)).collect();
                if found.is_empty() {
                    return self.error(op, start, att::ATTRIBUTE_NOT_FOUND);
                }
                let mut rsp = vec![att::FIND_INFO_RSP, 1];
                for h in found {
                    rsp.extend_from_slice(&h.to_le_bytes());
                    rsp.extend_from_slice(&att::CLIENT_CONFIG.to_le_bytes());
                }
                self.out.push_back(rsp);
            }
            att::WRITE_REQ => {
                let handle = u16_at(1);
                let value = pdu.get(3..).unwrap_or_default().to_vec();
                if handle == WRITE_VALUE && self.busy > 0 {
                    self.busy -= 1;
                    self.refused += 1;
                    return self.error(op, handle, super::BUSY);
                }
                self.writes.push((handle, value.clone()));
                self.out.push_back(vec![att::WRITE_RSP]);
                if handle == WRITE_VALUE {
                    self.commands.extend_from_slice(&value);
                    self.partial.extend_from_slice(&value);
                    self.take_commands();
                    if self.drop_after == Some(self.written_to(WRITE_VALUE).len()) {
                        self.dropped = true;
                    }
                }
            }
            att::CONFIRMATION => self.unconfirmed = false,
            _ => self.error(op, 0, att::REQUEST_NOT_SUPPORTED),
        }
    }
}

/// The pretend cutter's end of the channel.
pub struct FakeCutter(pub Arc<Mutex<State>>);

impl Link for FakeCutter {
    fn send(&mut self, pdu: &[u8]) -> Result<(), LinkError> {
        let mut s = self.0.lock().map_err(|_| LinkError::Dropped)?;
        if s.dropped {
            return Err(LinkError::Dropped);
        }
        s.handle_request(pdu);
        Ok(())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, LinkError> {
        let next = {
            let mut s = self.0.lock().map_err(|_| LinkError::Dropped)?;
            if s.dropped {
                return Err(LinkError::Dropped);
            }
            match s.out.pop_front() {
                Some(pdu) => Some(pdu),
                None if !s.unconfirmed => {
                    let pdu = s.indications.pop_front();
                    s.unconfirmed = pdu.is_some();
                    pdu
                }
                None => None,
            }
        };
        if next.is_none() {
            // Nothing to say: wait a little, as a quiet channel would.
            std::thread::sleep(timeout.min(Duration::from_millis(2)));
        }
        Ok(next)
    }
}

/// A pretend system's Bluetooth.
pub struct FakeSystem {
    pub survey: Mutex<Survey>,
    pub cutter: Arc<Mutex<State>>,
    /// What it was asked to do, in order: "disconnect", "open", "reconnect".
    pub calls: Mutex<Vec<&'static str>>,
    pub slept: Mutex<Vec<Duration>>,
    /// Why opening the channel fails, if it does.
    pub open_error: Mutex<Option<OpenError>>,
}

impl FakeSystem {
    /// No Bluetooth adapter at all.
    pub fn none() -> Self {
        Self::with(Survey::default())
    }

    pub fn with(survey: Survey) -> Self {
        Self {
            survey: Mutex::new(survey),
            cutter: Arc::new(Mutex::new(State::default())),
            calls: Mutex::new(Vec::new()),
            slept: Mutex::new(Vec::new()),
            open_error: Mutex::new(None),
        }
    }

    /// Bluetooth on, and a Cameo 5 Alpha paired with it.
    pub fn alpha() -> Self {
        Self::with(Survey { adapter: true, powered: true, cutters: vec![alpha()] })
    }

    pub fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().unwrap().clone()
    }
}

/// The paired Cameo 5 Alpha the pretend system knows.
pub fn alpha() -> BluetoothCutter {
    BluetoothCutter {
        path: "/org/bluez/hci0/dev_C0_1B_41_D0_BA_C4".into(),
        address: "C0:1B:41:D0:BA:C4".into(),
        random_address: true,
        name: "CAMEO 5 ALPHA-728461C".into(),
        model: gpgl::model_for_bluetooth("CAMEO 5 ALPHA-728461C"),
        paired: true,
        connected: false,
    }
}

impl System for FakeSystem {
    fn survey(&self) -> Result<Survey, String> {
        Ok(self.survey.lock().unwrap().clone())
    }

    fn disconnect(&self, cutter: &BluetoothCutter) -> Result<(), String> {
        self.calls.lock().unwrap().push("disconnect");
        for c in self.survey.lock().unwrap().cutters.iter_mut().filter(|c| c.address == cutter.address) {
            c.connected = false;
        }
        Ok(())
    }

    fn reconnect(&self, cutter: &BluetoothCutter) {
        self.calls.lock().unwrap().push("reconnect");
        for c in self.survey.lock().unwrap().cutters.iter_mut().filter(|c| c.address == cutter.address) {
            c.connected = true;
        }
    }

    fn open(&self, _cutter: &BluetoothCutter) -> Result<Box<dyn Link>, OpenError> {
        self.calls.lock().unwrap().push("open");
        match self.open_error.lock().unwrap().clone() {
            Some(e) => Err(e),
            None => Ok(Box::new(FakeCutter(self.cutter.clone()))),
        }
    }

    fn sleep(&self, d: Duration) {
        self.slept.lock().unwrap().push(d);
    }
}
