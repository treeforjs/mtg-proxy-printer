//! The real system's Bluetooth: BlueZ over D-Bus for the adapter and the devices it knows,
//! and the kernel's Bluetooth socket for the cutter's ATT channel.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bluer::l2cap::{SeqPacket, Socket, SocketAddr};
use bluer::{Address, AddressType};
use zbus::blocking::Connection;
use zbus::zvariant::{Array, OwnedObjectPath, OwnedValue, Value};

use super::att::{Link, LinkError};
use super::{BluetoothCutter, OpenError, Survey, System};

const BLUEZ: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const ADAPTER: &str = "org.bluez.Adapter1";
/// The ATT channel's fixed channel number.
const ATT_CID: u16 = 0x0004;
/// How long connecting may take before the cutter counts as out of reach.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// How long a D-Bus call to BlueZ may take: BlueZ's own connect gives up well before.
const CALL_TIMEOUT: Duration = Duration::from_secs(40);

// Errors the kernel gives for Bluetooth sockets (Linux's numbers).
const EBUSY: i32 = 16;
const EACCES: i32 = 13;
const EBADE: i32 = 52;
const ENETDOWN: i32 = 100;
const ECONNABORTED: i32 = 103;
const ECONNRESET: i32 = 104;
const ENOTCONN: i32 = 107;
const ETIMEDOUT: i32 = 110;
const ECONNREFUSED: i32 = 111;
const EHOSTDOWN: i32 = 112;
const EHOSTUNREACH: i32 = 113;
const EPIPE: i32 = 32;
const ENODEV: i32 = 19;
const EKEYREJECTED: i32 = 129;

type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// BlueZ, through one connection to the system bus, made when it's first needed.
pub struct Bluez {
    bus: Mutex<Option<Connection>>,
}

fn bluez() -> Arc<Bluez> {
    static BLUEZ: OnceLock<Arc<Bluez>> = OnceLock::new();
    BLUEZ.get_or_init(|| Arc::new(Bluez { bus: Mutex::new(None) })).clone()
}

/// The one BlueZ the app uses.
pub fn shared() -> Arc<dyn System> {
    bluez()
}

fn unwrap<'a>(v: &'a Value<'a>) -> &'a Value<'a> {
    match v {
        Value::Value(inner) => inner,
        v => v,
    }
}

fn flag(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    props.get(key).and_then(|v| bool::try_from(unwrap(v)).ok()).unwrap_or(false)
}

fn text(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    props.get(key).and_then(|v| <&str>::try_from(unwrap(v)).ok()).map(str::to_owned)
}

fn texts(props: &HashMap<String, OwnedValue>, key: &str) -> Vec<String> {
    let Some(list) = props.get(key).and_then(|v| <&Array>::try_from(unwrap(v)).ok()) else { return Vec::new() };
    list.inner().iter().filter_map(|v| <&str>::try_from(v).ok().map(str::to_owned)).collect()
}

/// A survey from BlueZ's objects: the adapters, and the devices that are cutters.
fn survey_of(objects: &Objects) -> Survey {
    let mut survey = Survey::default();
    for interfaces in objects.values() {
        if let Some(a) = interfaces.get(ADAPTER) {
            survey.adapter = true;
            survey.powered |= flag(a, "Powered");
        }
    }
    let mut cutters: Vec<(String, BluetoothCutter)> = objects
        .iter()
        .filter_map(|(path, interfaces)| {
            let d = interfaces.get(DEVICE)?;
            let name = text(d, "Name").or_else(|| text(d, "Alias")).unwrap_or_default();
            if !super::is_cutter(&name, &texts(d, "UUIDs")) {
                return None;
            }
            let cutter = BluetoothCutter {
                path: path.to_string(),
                address: text(d, "Address")?,
                random_address: text(d, "AddressType").as_deref() == Some("random"),
                model: crate::cutter::gpgl::model_for_bluetooth(&name),
                name,
                paired: flag(d, "Paired"),
                connected: flag(d, "Connected"),
            };
            Some((path.to_string(), cutter))
        })
        .collect();
    cutters.sort_by(|a, b| a.0.cmp(&b.0));
    survey.cutters = cutters.into_iter().map(|(_, c)| c).collect();
    survey
}

impl Bluez {
    fn bus(&self) -> Result<Connection, String> {
        let mut bus = self.bus.lock().map_err(|_| "the D-Bus connection broke".to_owned())?;
        if let Some(c) = bus.as_ref() {
            return Ok(c.clone());
        }
        let c = zbus::blocking::connection::Builder::system()
            .and_then(|b| b.method_timeout(CALL_TIMEOUT).build())
            .map_err(|e| format!("couldn't reach the system bus ({e})"))?;
        *bus = Some(c.clone());
        Ok(c)
    }

    fn call(&self, path: &str, iface: &str, method: &str) -> Result<zbus::Message, String> {
        let bus = self.bus()?;
        bus.call_method(Some(BLUEZ), path, Some(iface), method, &()).map_err(|e| {
            if matches!(e, zbus::Error::InputOutput(_)) {
                // The bus went away: make a new connection next time.
                if let Ok(mut b) = self.bus.lock() {
                    *b = None;
                }
            }
            e.to_string()
        })
    }

    fn objects(&self) -> Result<Objects, String> {
        let reply = self.call("/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects").map_err(|e| {
            if e.contains("ServiceUnknown") || e.contains("NameHasNoOwner") {
                "the system's Bluetooth service (BlueZ) isn't running".to_owned()
            } else {
                format!("couldn't ask the system's Bluetooth service: {e}")
            }
        })?;
        reply.body().deserialize::<Objects>().map_err(|e| format!("couldn't read the system's Bluetooth devices: {e}"))
    }
}

impl System for Bluez {
    fn survey(&self) -> Result<Survey, String> {
        Ok(survey_of(&self.objects()?))
    }

    fn disconnect(&self, cutter: &BluetoothCutter) -> Result<(), String> {
        self.call(&cutter.path, DEVICE, "Disconnect").map(|_| ()).map_err(|e| format!("couldn't take the cutter over from BlueZ: {e}"))
    }

    fn reconnect(&self, cutter: &BluetoothCutter) {
        let path = cutter.path.clone();
        let bluez = bluez();
        std::thread::spawn(move || {
            // The link goes down a moment after the channel closes; BlueZ connects once it has.
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                let down = bluez
                    .objects()
                    .ok()
                    .and_then(|o| o.into_iter().find(|(p, _)| p.as_str() == path))
                    .and_then(|(_, i)| i.get(DEVICE).map(|d| !flag(d, "Connected")))
                    .unwrap_or(true);
                if down {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            let _ = bluez.call(&path, DEVICE, "Connect");
        });
    }

    fn open(&self, cutter: &BluetoothCutter) -> Result<Box<dyn Link>, OpenError> {
        let addr: Address = cutter.address.parse().map_err(|_| OpenError::Other(format!("{} isn't a Bluetooth address", cutter.address)))?;
        let kind = if cutter.random_address { AddressType::LeRandom } else { AddressType::LePublic };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| OpenError::Other(e.to_string()))?;
        let socket = rt.block_on(async {
            let socket = Socket::<SeqPacket>::new_seq_packet()?;
            socket.bind(SocketAddr { addr: Address::any(), addr_type: AddressType::LePublic, psm: 0, cid: ATT_CID })?;
            // Encrypted with the keys from pairing, as BlueZ does for a paired device. A
            // device that isn't paired is never connected, so this never pairs.
            socket.set_security(bluer::l2cap::Security { level: bluer::l2cap::SecurityLevel::Medium, key_size: 0 })?;
            match tokio::time::timeout(CONNECT_TIMEOUT, socket.connect(SocketAddr { addr, addr_type: kind, psm: 0, cid: ATT_CID })).await {
                Ok(r) => r,
                Err(_) => Err(std::io::Error::from_raw_os_error(ETIMEDOUT)),
            }
        });
        match socket {
            Ok(socket) => Ok(Box::new(AttSocket { rt, socket, buf: vec![0; 512] })),
            Err(e) => Err(match e.raw_os_error() {
                Some(ETIMEDOUT | EHOSTDOWN | ECONNREFUSED | ECONNABORTED | ECONNRESET) => OpenError::OutOfRange,
                Some(EBUSY) => OpenError::Busy,
                Some(EACCES | EBADE | EKEYREJECTED) => OpenError::PairingLost,
                Some(ENETDOWN | ENODEV | EHOSTUNREACH) => OpenError::Off,
                _ => OpenError::Other(e.to_string()),
            }),
        }
    }
}

/// The cutter's ATT channel: a sequential-packet socket, driven by a runtime of its own.
struct AttSocket {
    rt: tokio::runtime::Runtime,
    socket: SeqPacket,
    buf: Vec<u8>,
}

fn link_error(e: &std::io::Error) -> LinkError {
    match e.raw_os_error() {
        Some(ENOTCONN | ECONNRESET | ECONNABORTED | EPIPE | ETIMEDOUT | EHOSTDOWN | EHOSTUNREACH | ENETDOWN) => LinkError::Dropped,
        _ => LinkError::Other(e.to_string()),
    }
}

impl Link for AttSocket {
    fn send(&mut self, pdu: &[u8]) -> Result<(), LinkError> {
        self.rt.block_on(self.socket.send(pdu)).map(|_| ()).map_err(|e| link_error(&e))
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, LinkError> {
        let Self { rt, socket, buf } = self;
        match rt.block_on(async { tokio::time::timeout(timeout, socket.recv(buf)).await }) {
            Err(_) => Ok(None),
            // The other end closed it.
            Ok(Ok(0)) => Err(LinkError::Dropped),
            Ok(Ok(n)) => Ok(Some(buf.get(..n).unwrap_or_default().to_vec())),
            Ok(Err(e)) => Err(link_error(&e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(list: &[(&str, Value<'static>)]) -> HashMap<String, OwnedValue> {
        list.iter().map(|(k, v)| ((*k).to_owned(), OwnedValue::try_from(v.try_clone().unwrap()).unwrap())).collect()
    }

    #[test]
    fn bluez_objects_make_a_survey_of_the_cutters() {
        let path = |p: &str| OwnedObjectPath::try_from(p.to_owned()).unwrap();
        let mut objects: Objects = HashMap::new();
        objects.insert(path("/org/bluez/hci0"), HashMap::from([(ADAPTER.to_owned(), props(&[("Powered", Value::from(true))]))]));
        let device = |name: &'static str, address: &'static str, paired: bool, uuids: Vec<&'static str>| {
            HashMap::from([(
                DEVICE.to_owned(),
                props(&[
                    ("Name", Value::from(name)),
                    ("Address", Value::from(address)),
                    ("AddressType", Value::from("random")),
                    ("Paired", Value::from(paired)),
                    ("Connected", Value::from(true)),
                    ("UUIDs", Value::from(uuids)),
                ]),
            )])
        };
        objects.insert(path("/org/bluez/hci0/dev_C7_4E_2A_91_5D_08"), device("CAMEO 5 ALPHA-3F09A2E", "C7:4E:2A:91:5D:08", true, vec![]));
        objects.insert(path("/org/bluez/hci0/dev_04_00_6E_D1_A9_DB"), device("Earbuds", "04:00:6E:D1:A9:DB", true, vec![]));
        // Unnamed, but with the cutter's service.
        let service = "e2088282-4fde-42f9-bb22-6ec3c7ed8f91";
        objects.insert(path("/org/bluez/hci0/dev_D0_00_00_00_00_01"), device("", "D0:00:00:00:00:01", false, vec![service]));
        let s = survey_of(&objects);
        assert!(s.adapter && s.powered);
        assert_eq!(s.cutters.len(), 2, "{s:?}");
        let alpha = s.cutters.iter().find(|c| c.name.starts_with("CAMEO")).unwrap();
        assert_eq!(alpha.model.map(|m| m.name), Some("Cameo 5 Alpha"));
        assert!(alpha.paired && alpha.connected && alpha.random_address);
        assert_eq!(alpha.path, "/org/bluez/hci0/dev_C7_4E_2A_91_5D_08");
        let other = s.cutters.iter().find(|c| c.name.is_empty()).unwrap();
        assert!(!other.paired && other.model.is_none());
        // Bluetooth switched off.
        objects.insert(path("/org/bluez/hci0"), HashMap::from([(ADAPTER.to_owned(), props(&[("Powered", Value::from(false))]))]));
        let s = survey_of(&objects);
        assert!(s.adapter && !s.powered);
        assert!(!survey_of(&HashMap::new()).adapter);
    }
}
