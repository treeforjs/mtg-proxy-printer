//! Just enough IPP to ask CUPS about a printer: its paper types, ink levels and state.
//!
//! CUPS answers IPP over HTTP on localhost:631 (or wherever `CUPS_SERVER` points). Only the
//! Get-Printer-Attributes and CUPS-Get-Default operations are needed, so this encodes those
//! requests and reads the attributes of a response into plain values.

use std::collections::BTreeMap;
use std::time::Duration;

const GET_PRINTER_ATTRIBUTES: u16 = 0x000B;
const CUPS_GET_DEFAULT: u16 = 0x4001;

// Delimiter tags.
const OPERATION_ATTRIBUTES: u8 = 0x01;
const END_OF_ATTRIBUTES: u8 = 0x03;

// Value tags.
const INTEGER: u8 = 0x21;
const BOOLEAN: u8 = 0x22;
const ENUM: u8 = 0x23;
const OCTET_STRING: u8 = 0x30;
const BEGIN_COLLECTION: u8 = 0x34;
const TEXT_WITH_LANGUAGE: u8 = 0x35;
const NAME_WITH_LANGUAGE: u8 = 0x36;
const END_COLLECTION: u8 = 0x37;
const KEYWORD: u8 = 0x44;
const URI: u8 = 0x45;
const CHARSET: u8 = 0x47;
const NATURAL_LANGUAGE: u8 = 0x48;

/// One value of an attribute, as far as the app cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Bool(bool),
    Text(String),
    /// Dates, resolutions, ranges, collections and out-of-band values.
    Other,
}

/// The attributes of a response, by name. Attributes in later groups don't replace earlier ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attributes(pub BTreeMap<String, Vec<Value>>);

impl Attributes {
    pub fn ints(&self, name: &str) -> Vec<i32> {
        self.0.get(name).map_or_else(Vec::new, |v| v.iter().filter_map(|v| if let Value::Int(i) = v { Some(*i) } else { None }).collect())
    }

    pub fn texts(&self, name: &str) -> Vec<String> {
        self.0.get(name).map_or_else(Vec::new, |v| v.iter().filter_map(|v| if let Value::Text(s) = v { Some(s.clone()) } else { None }).collect())
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.texts(name).into_iter().next()
    }

    pub fn int(&self, name: &str) -> Option<i32> {
        self.ints(name).into_iter().next()
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        self.0.get(name)?.iter().find_map(|v| if let Value::Bool(b) = v { Some(*b) } else { None })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IppError(pub String);

impl std::fmt::Display for IppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn push_value(out: &mut Vec<u8>, tag: u8, name: &str, value: &[u8]) {
    out.push(tag);
    out.extend_from_slice(&u16::try_from(name.len()).unwrap_or(u16::MAX).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(&u16::try_from(value.len()).unwrap_or(u16::MAX).to_be_bytes());
    out.extend_from_slice(value);
}

/// An IPP 2.0 request: the operation, its printer (if any), and the attributes wanted back.
pub fn encode_request(operation: u16, printer_uri: Option<&str>, requested: &[&str]) -> Vec<u8> {
    let mut out = vec![2, 0];
    out.extend_from_slice(&operation.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.push(OPERATION_ATTRIBUTES);
    push_value(&mut out, CHARSET, "attributes-charset", b"utf-8");
    push_value(&mut out, NATURAL_LANGUAGE, "attributes-natural-language", b"en");
    if let Some(uri) = printer_uri {
        push_value(&mut out, URI, "printer-uri", uri.as_bytes());
    }
    for (i, name) in requested.iter().enumerate() {
        // Further values of the same attribute have an empty name.
        push_value(&mut out, KEYWORD, if i == 0 { "requested-attributes" } else { "" }, name.as_bytes());
    }
    out.push(END_OF_ATTRIBUTES);
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], IppError> {
        let end = self.at.checked_add(n).filter(|e| *e <= self.bytes.len()).ok_or_else(|| IppError("The printer's answer was cut short.".into()))?;
        let s = self.bytes.get(self.at..end).ok_or_else(|| IppError("The printer's answer was cut short.".into()))?;
        self.at = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, IppError> {
        self.take(1)?.first().copied().ok_or_else(|| IppError("The printer's answer was cut short.".into()))
    }

    fn u16(&mut self) -> Result<u16, IppError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b.first().copied().unwrap_or(0), b.get(1).copied().unwrap_or(0)]))
    }
}

fn utf8(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn decode_value(tag: u8, raw: &[u8]) -> Value {
    match tag {
        INTEGER | ENUM => <[u8; 4]>::try_from(raw).map_or(Value::Other, |b| Value::Int(i32::from_be_bytes(b))),
        BOOLEAN if raw.len() == 1 => Value::Bool(raw.first().is_some_and(|b| *b != 0)),
        TEXT_WITH_LANGUAGE | NAME_WITH_LANGUAGE => {
            // A language, then the text, each with its own length.
            let mut r = Reader { bytes: raw, at: 0 };
            let text = (|| {
                let n = r.u16()? as usize;
                r.take(n)?;
                let n = r.u16()? as usize;
                Ok::<_, IppError>(utf8(r.take(n)?))
            })();
            text.map_or(Value::Other, Value::Text)
        }
        // Text, name, keyword, URI, URI scheme, charset, language, MIME type, and octet strings
        // (printer-supply is one).
        0x41..=0x49 | OCTET_STRING => Value::Text(utf8(raw)),
        _ => Value::Other,
    }
}

/// The status code and attributes of a response.
pub fn decode_response(bytes: &[u8]) -> Result<(u16, Attributes), IppError> {
    let mut r = Reader { bytes, at: 0 };
    r.take(2)?; // version
    let status = r.u16()?;
    r.take(4)?; // request id
    let mut attrs = Attributes::default();
    // Which attribute values belong to, and whether it was already in an earlier group.
    let mut current: Option<(String, bool)> = None;
    let mut depth = 0usize;
    loop {
        let tag = r.u8()?;
        if tag == END_OF_ATTRIBUTES {
            break;
        }
        if tag < 0x10 {
            // The start of another group.
            current = None;
            continue;
        }
        let name_len = r.u16()? as usize;
        let name = utf8(r.take(name_len)?);
        let value_len = r.u16()? as usize;
        let raw = r.take(value_len)?;
        // Members of a collection are skipped; the collection itself counts as one value.
        if depth > 0 {
            match tag {
                BEGIN_COLLECTION => depth += 1,
                END_COLLECTION => depth -= 1,
                _ => {}
            }
            continue;
        }
        if !name.is_empty() {
            let seen = attrs.0.contains_key(&name);
            current = Some((name, seen));
        }
        let value = if tag == BEGIN_COLLECTION {
            depth = 1;
            Value::Other
        } else {
            decode_value(tag, raw)
        };
        if let Some((name, false)) = &current {
            attrs.0.entry(name.clone()).or_default().push(value);
        }
    }
    Ok((status, attrs))
}

/// Where CUPS listens: `CUPS_SERVER` when it names a host, else localhost:631.
pub fn server() -> String {
    std::env::var("CUPS_SERVER")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.starts_with('/'))
        .map(|s| if s.contains(':') { s } else { format!("{s}:631") })
        .unwrap_or_else(|| "localhost:631".to_owned())
}

/// A queue name made safe for a URL path.
pub fn path_escape(name: &str) -> String {
    name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).http_status_as_error(false).build().into()
}

fn unreachable(e: impl std::fmt::Display) -> IppError {
    IppError(format!("Couldn't reach CUPS at {}: {e}", server()))
}

fn post(path: &str, body: &[u8]) -> Result<Attributes, IppError> {
    let url = format!("http://{}{path}", server());
    let mut resp = agent().post(&url).header("Content-Type", "application/ipp").send(body).map_err(unreachable)?;
    let http = resp.status().as_u16();
    if http != 200 {
        return Err(IppError(format!("CUPS answered with HTTP {http}.")));
    }
    let bytes = resp.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec().map_err(unreachable)?;
    let (status, attrs) = decode_response(&bytes)?;
    if status >= 0x0100 {
        let message = attrs.text("status-message").unwrap_or_default();
        return Err(match status {
            0x0406 => not_found(),
            _ if message.is_empty() => IppError(format!("CUPS refused the request (status 0x{status:04x}).")),
            _ => IppError(format!("CUPS refused the request: {message}")),
        });
    }
    Ok(attrs)
}

/// The error for a queue CUPS doesn't have.
pub fn not_found() -> IppError {
    IppError("CUPS doesn't have that printer.".into())
}

/// The attributes of a CUPS queue.
pub fn printer_attributes(queue: &str, requested: &[&str]) -> Result<Attributes, IppError> {
    let path = format!("/printers/{}", path_escape(queue));
    let uri = format!("ipp://localhost{path}");
    post(&path, &encode_request(GET_PRINTER_ATTRIBUTES, Some(&uri), requested))
}

/// The name of the default queue, if there is one.
pub fn default_printer() -> Result<Option<String>, IppError> {
    match post("/", &encode_request(CUPS_GET_DEFAULT, None, &["printer-name"])) {
        Ok(a) => Ok(a.text("printer-name")),
        // client-error-not-found: no default.
        Err(e) if e == not_found() => Ok(None),
        Err(e) => Err(e),
    }
}

/// The PPD file CUPS keeps for a queue; None when the queue has none (some driverless ones).
pub fn printer_ppd(queue: &str) -> Result<Option<String>, IppError> {
    let url = format!("http://{}/printers/{}.ppd", server(), path_escape(queue));
    let mut resp = agent().get(&url).call().map_err(unreachable)?;
    match resp.status().as_u16() {
        200 => {
            let bytes = resp.body_mut().with_config().limit(16 * 1024 * 1024).read_to_vec().map_err(unreachable)?;
            Ok(Some(utf8(&bytes)))
        }
        404 => Ok(None),
        s => Err(IppError(format!("CUPS answered with HTTP {s} for the printer's PPD."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One attribute value, encoded.
    fn value(out: &mut Vec<u8>, tag: u8, name: &str, v: &[u8]) {
        push_value(out, tag, name, v);
    }

    #[test]
    fn encodes_get_printer_attributes() {
        let b = encode_request(GET_PRINTER_ATTRIBUTES, Some("ipp://localhost/printers/ET"), &["marker-levels", "marker-names"]);
        assert_eq!(&b[..8], &[2, 0, 0, 0x0B, 0, 0, 0, 1], "version 2.0, the operation, request 1");
        assert_eq!(b[8], OPERATION_ATTRIBUTES);
        assert_eq!(*b.last().unwrap(), END_OF_ATTRIBUTES);
        let text = String::from_utf8_lossy(&b);
        assert!(text.contains("attributes-charset") && text.contains("utf-8") && text.contains("ipp://localhost/printers/ET"));
        // The second keyword has an empty name: an additional value of requested-attributes.
        let second = b.windows(16).position(|w| w == b"\x00\x00\x00\x0cmarker-names").map(|i| b[i - 1]);
        assert_eq!(second, Some(KEYWORD));
        let default = encode_request(CUPS_GET_DEFAULT, None, &["printer-name"]);
        assert!(!String::from_utf8_lossy(&default).contains("printer-uri"));
    }

    #[test]
    fn decodes_values_groups_and_collections() {
        let mut b = vec![2, 0, 0, 0, 0, 0, 0, 1, OPERATION_ATTRIBUTES];
        value(&mut b, CHARSET, "attributes-charset", b"utf-8");
        b.push(0x04); // printer attributes
        value(&mut b, 0x42, "marker-names", b"Black ink");
        value(&mut b, 0x42, "", b"Cyan ink");
        value(&mut b, INTEGER, "marker-levels", &80i32.to_be_bytes());
        value(&mut b, INTEGER, "", &(-3i32).to_be_bytes());
        value(&mut b, ENUM, "printer-state", &3i32.to_be_bytes());
        value(&mut b, BOOLEAN, "printer-is-accepting-jobs", &[1]);
        // A collection with a nested collection inside, then an ordinary attribute after it.
        value(&mut b, BEGIN_COLLECTION, "media-col-default", b"");
        value(&mut b, 0x4A, "", b"media-size");
        value(&mut b, BEGIN_COLLECTION, "", b"");
        value(&mut b, 0x4A, "", b"x-dimension");
        value(&mut b, INTEGER, "", &21590i32.to_be_bytes());
        value(&mut b, END_COLLECTION, "", b"");
        value(&mut b, 0x4A, "", b"media-type");
        value(&mut b, KEYWORD, "", b"stationery");
        value(&mut b, END_COLLECTION, "", b"");
        let mut with_lang = Vec::new();
        with_lang.extend_from_slice(&2u16.to_be_bytes());
        with_lang.extend_from_slice(b"en");
        with_lang.extend_from_slice(&5u16.to_be_bytes());
        with_lang.extend_from_slice(b"Ready");
        value(&mut b, TEXT_WITH_LANGUAGE, "printer-state-message", &with_lang);
        value(&mut b, 0x13, "printer-info", b""); // no-value
        value(&mut b, OCTET_STRING, "printer-supply", b"index=1;type=ink;level=40;");
        b.push(END_OF_ATTRIBUTES);
        let (status, a) = decode_response(&b).unwrap();
        assert_eq!(status, 0);
        assert_eq!(a.texts("marker-names"), ["Black ink", "Cyan ink"]);
        assert_eq!(a.ints("marker-levels"), [80, -3]);
        assert_eq!((a.int("printer-state"), a.bool("printer-is-accepting-jobs")), (Some(3), Some(true)));
        assert_eq!(a.0.get("media-col-default"), Some(&vec![Value::Other]), "a collection is one value, its members skipped");
        assert!(!a.0.contains_key("media-type") && !a.0.contains_key("x-dimension"));
        assert_eq!(a.text("printer-state-message").as_deref(), Some("Ready"));
        assert_eq!(a.0.get("printer-info"), Some(&vec![Value::Other]));
        assert_eq!(a.text("printer-supply").as_deref(), Some("index=1;type=ink;level=40;"));
    }

    #[test]
    fn short_answers_are_errors() {
        let mut b = vec![2, 0, 0, 0, 0, 0, 0, 1, 0x04];
        value(&mut b, 0x42, "marker-names", b"Black ink");
        b.truncate(b.len() - 3);
        assert!(decode_response(&b).is_err());
        assert!(decode_response(&[2, 0]).is_err());
    }

    #[test]
    fn escapes_queue_names_and_finds_the_server() {
        assert_eq!(path_escape("EPSON_ET-2980 Series"), "EPSON_ET-2980%20Series");
        // Only checks the shape: the variable may be set where the tests run.
        assert!(server().contains(':'));
    }
}
