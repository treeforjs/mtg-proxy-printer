//! A small GATT client spoken straight over the cutter's ATT channel: finding its service and
//! characteristics, writing with a response, and taking its notifications and indications.
//!
//! The system's Bluetooth service (BlueZ) can't be asked to do this for a Silhouette cutter:
//! it connects one and then shows none of its services. So the app opens the cutter's ATT
//! channel itself, as a socket, and speaks the few ATT requests it needs (Bluetooth Core
//! Specification, Vol 3, Part F). Everything here works on whole ATT packets through a
//! [`Link`], so it's tested against a pretend cutter.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const ERROR_RSP: u8 = 0x01;
pub const MTU_REQ: u8 = 0x02;
pub const MTU_RSP: u8 = 0x03;
pub const FIND_INFO_REQ: u8 = 0x04;
pub const FIND_INFO_RSP: u8 = 0x05;
pub const FIND_BY_TYPE_REQ: u8 = 0x06;
pub const READ_BY_TYPE_REQ: u8 = 0x08;
pub const READ_BY_TYPE_RSP: u8 = 0x09;
pub const READ_REQ: u8 = 0x0a;
pub const READ_BY_GROUP_REQ: u8 = 0x10;
pub const READ_BY_GROUP_RSP: u8 = 0x11;
pub const WRITE_REQ: u8 = 0x12;
pub const WRITE_RSP: u8 = 0x13;
pub const NOTIFICATION: u8 = 0x1b;
pub const INDICATION: u8 = 0x1d;
pub const CONFIRMATION: u8 = 0x1e;

/// "Attribute Not Found": the end of a search.
pub const ATTRIBUTE_NOT_FOUND: u8 = 0x0a;
pub const REQUEST_NOT_SUPPORTED: u8 = 0x06;

pub const PRIMARY_SERVICE: u16 = 0x2800;
pub const CHARACTERISTIC: u16 = 0x2803;
pub const CLIENT_CONFIG: u16 = 0x2902;

/// Characteristic properties.
pub const PROP_WRITE: u8 = 0x08;
pub const PROP_NOTIFY: u8 = 0x10;
pub const PROP_INDICATE: u8 = 0x20;

/// The ATT packet size both sides start with, and the app keeps to.
pub const DEFAULT_MTU: u16 = 23;
/// How long a request may wait for its answer before the channel counts as gone (the ATT
/// transaction timeout).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The cutter's ATT channel: whole ATT packets each way.
pub trait Link: Send {
    fn send(&mut self, pdu: &[u8]) -> Result<(), LinkError>;
    /// The next packet, or None if none came within `timeout`.
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, LinkError>;
}

impl<L: Link + ?Sized> Link for Box<L> {
    fn send(&mut self, pdu: &[u8]) -> Result<(), LinkError> {
        (**self).send(pdu)
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, LinkError> {
        (**self).recv(timeout)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// The connection went: switched off, out of range, or closed.
    Dropped,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttError {
    /// The cutter answered with an ATT error code.
    Refused(u8),
    Link(LinkError),
    /// No answer within the ATT transaction timeout.
    NoAnswer,
    /// An answer that doesn't read as ATT.
    Garbled,
}

impl From<LinkError> for AttError {
    fn from(e: LinkError) -> Self {
        AttError::Link(e)
    }
}

/// A 128-bit UUID as it's sent: least significant byte first.
pub fn uuid_bytes(uuid: u128) -> [u8; 16] {
    uuid.to_le_bytes()
}

/// A 16-bit UUID in full, on the Bluetooth base UUID.
pub const fn uuid16(short: u16) -> u128 {
    ((short as u128) << 96) | 0x0000_0000_0000_1000_8000_0080_5f9b_34fb
}

/// A UUID as an answer gives it: 2 or 16 bytes, least significant first.
fn read_uuid(bytes: &[u8]) -> Option<u128> {
    match bytes.len() {
        2 => Some(uuid16(u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]))),
        16 => Some(u128::from_le_bytes(bytes.try_into().ok()?)),
        _ => None,
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

/// A characteristic: where its declaration and value are, what it can do, and its UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Characteristic {
    pub decl: u16,
    pub properties: u8,
    pub value: u16,
    pub uuid: u128,
}

/// The client: requests one at a time, with the notifications and indications that arrive
/// meanwhile kept for [`Gatt::next_value`].
pub struct Gatt<L: Link> {
    link: L,
    /// Values sent by the cutter, not taken yet: its handle and the value.
    pending: VecDeque<(u16, Vec<u8>)>,
}

impl<L: Link> Gatt<L> {
    pub fn new(link: L) -> Self {
        Self { link, pending: VecDeque::new() }
    }

    pub fn link_mut(&mut self) -> &mut L {
        &mut self.link
    }

    /// Deal with a packet that isn't the answer being waited for: keep a value, confirm an
    /// indication, and answer the cutter's own requests (it may look at this side's
    /// services, of which there are none here). Returns the packet when it's an answer.
    fn take(&mut self, pdu: Vec<u8>) -> Result<Option<Vec<u8>>, AttError> {
        let Some(&op) = pdu.first() else { return Ok(None) };
        match op {
            NOTIFICATION | INDICATION => {
                let handle = u16_at(&pdu, 1).ok_or(AttError::Garbled)?;
                self.pending.push_back((handle, pdu.get(3..).unwrap_or_default().to_vec()));
                if op == INDICATION {
                    self.link.send(&[CONFIRMATION])?;
                }
                Ok(None)
            }
            MTU_REQ => {
                let [lo, hi] = DEFAULT_MTU.to_le_bytes();
                self.link.send(&[MTU_RSP, lo, hi])?;
                Ok(None)
            }
            // A search of this side's attributes: there are none.
            FIND_INFO_REQ | FIND_BY_TYPE_REQ | READ_BY_TYPE_REQ | READ_BY_GROUP_REQ => {
                let [lo, hi] = u16_at(&pdu, 1).unwrap_or(0).to_le_bytes();
                self.link.send(&[ERROR_RSP, op, lo, hi, ATTRIBUTE_NOT_FOUND])?;
                Ok(None)
            }
            CONFIRMATION => Ok(None),
            // Any other request (commands, with bit 6 set, have no answer).
            op if op & 0x01 == 0 && op & 0x40 == 0 => {
                self.link.send(&[ERROR_RSP, op, 0, 0, REQUEST_NOT_SUPPORTED])?;
                Ok(None)
            }
            _ => Ok(Some(pdu)),
        }
    }

    /// Send a request and wait for its answer, `answer` or an error.
    pub fn request(&mut self, pdu: &[u8], answer: u8) -> Result<Vec<u8>, AttError> {
        let asked = *pdu.first().ok_or(AttError::Garbled)?;
        self.link.send(pdu)?;
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(AttError::NoAnswer);
            }
            let Some(got) = self.link.recv(left)? else { continue };
            let Some(got) = self.take(got)? else { continue };
            match got.first() {
                Some(&op) if op == answer => return Ok(got),
                Some(&ERROR_RSP) if got.get(1) == Some(&asked) => return Err(AttError::Refused(*got.get(4).ok_or(AttError::Garbled)?)),
                // An answer to something else: not this request's.
                _ => {}
            }
        }
    }

    /// The handle range of the primary service with this UUID.
    pub fn find_service(&mut self, uuid: u128) -> Result<Option<(u16, u16)>, AttError> {
        let mut start = 1u16;
        loop {
            let [s0, s1] = start.to_le_bytes();
            let [t0, t1] = PRIMARY_SERVICE.to_le_bytes();
            let rsp = match self.request(&[READ_BY_GROUP_REQ, s0, s1, 0xff, 0xff, t0, t1], READ_BY_GROUP_RSP) {
                Err(AttError::Refused(ATTRIBUTE_NOT_FOUND)) => return Ok(None),
                r => r?,
            };
            let len = usize::from(*rsp.get(1).ok_or(AttError::Garbled)?);
            if len < 6 {
                return Err(AttError::Garbled);
            }
            let mut last = start;
            for entry in rsp.get(2..).unwrap_or_default().chunks_exact(len) {
                let (first, end) = (u16_at(entry, 0).ok_or(AttError::Garbled)?, u16_at(entry, 2).ok_or(AttError::Garbled)?);
                if read_uuid(entry.get(4..).unwrap_or_default()) == Some(uuid) {
                    return Ok(Some((first, end)));
                }
                last = end;
            }
            if last == 0xffff || last < start {
                return Ok(None);
            }
            start = last + 1;
        }
    }

    /// The characteristics between two handles.
    pub fn characteristics(&mut self, first: u16, last: u16) -> Result<Vec<Characteristic>, AttError> {
        let mut out = Vec::new();
        let mut start = first;
        while start <= last {
            let ([s0, s1], [e0, e1], [t0, t1]) = (start.to_le_bytes(), last.to_le_bytes(), CHARACTERISTIC.to_le_bytes());
            let rsp = match self.request(&[READ_BY_TYPE_REQ, s0, s1, e0, e1, t0, t1], READ_BY_TYPE_RSP) {
                Err(AttError::Refused(ATTRIBUTE_NOT_FOUND)) => break,
                r => r?,
            };
            let len = usize::from(*rsp.get(1).ok_or(AttError::Garbled)?);
            if len < 7 {
                return Err(AttError::Garbled);
            }
            let mut at = start;
            for entry in rsp.get(2..).unwrap_or_default().chunks_exact(len) {
                let decl = u16_at(entry, 0).ok_or(AttError::Garbled)?;
                out.push(Characteristic {
                    decl,
                    properties: *entry.get(2).ok_or(AttError::Garbled)?,
                    value: u16_at(entry, 3).ok_or(AttError::Garbled)?,
                    uuid: read_uuid(entry.get(5..).unwrap_or_default()).ok_or(AttError::Garbled)?,
                });
                at = decl;
            }
            if at < start || at == u16::MAX {
                break;
            }
            start = at + 1;
        }
        Ok(out)
    }

    /// The client configuration descriptor between two handles, the ones after a
    /// characteristic's value.
    pub fn client_config(&mut self, first: u16, last: u16) -> Result<Option<u16>, AttError> {
        let mut start = first;
        while start <= last {
            let ([s0, s1], [e0, e1]) = (start.to_le_bytes(), last.to_le_bytes());
            let rsp = match self.request(&[FIND_INFO_REQ, s0, s1, e0, e1], FIND_INFO_RSP) {
                Err(AttError::Refused(ATTRIBUTE_NOT_FOUND)) => return Ok(None),
                r => r?,
            };
            let len = match rsp.get(1) {
                Some(1) => 4,
                Some(2) => 18,
                _ => return Err(AttError::Garbled),
            };
            let mut at = start;
            for entry in rsp.get(2..).unwrap_or_default().chunks_exact(len) {
                at = u16_at(entry, 0).ok_or(AttError::Garbled)?;
                if read_uuid(entry.get(2..).unwrap_or_default()) == Some(uuid16(CLIENT_CONFIG)) {
                    return Ok(Some(at));
                }
            }
            if at < start || at == u16::MAX {
                break;
            }
            start = at + 1;
        }
        Ok(None)
    }

    /// Write a value and wait for the cutter to take it.
    pub fn write(&mut self, handle: u16, value: &[u8]) -> Result<(), AttError> {
        let mut pdu = vec![WRITE_REQ];
        pdu.extend_from_slice(&handle.to_le_bytes());
        pdu.extend_from_slice(value);
        self.request(&pdu, WRITE_RSP).map(|_| ())
    }

    /// The next value the cutter sends, by notification or indication, or None if none comes
    /// within `timeout`.
    pub fn next_value(&mut self, timeout: Duration) -> Result<Option<(u16, Vec<u8>)>, AttError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(v) = self.pending.pop_front() {
                return Ok(Some(v));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.link.recv(left)? {
                // Anything else: an answer nobody waits for, left from a request given up on.
                Some(pdu) => {
                    self.take(pdu)?;
                }
                None if self.pending.is_empty() => return Ok(None),
                None => {}
            }
            if Instant::now() >= deadline && self.pending.is_empty() {
                return Ok(None);
            }
        }
    }
}
