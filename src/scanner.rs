//! Scanning through SANE's `scanimage` command, made the same way every time: colour, 300 dpi,
//! and the scanner's own brightness and contrast left at neutral where its driver offers them,
//! so scans of colour charts can be compared.

use std::path::Path;
use std::process::Command;

/// Plenty for measuring colour, and quick.
pub const DPI: u32 = 300;

/// How scans are read.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    /// Even out the lamp's light however much it varies over the glass, not only up to
    /// [`crate::colorcal::MAX_UNEVENNESS`].
    pub even_any: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scanner {
    /// SANE's name for it, as `scanimage -d` takes it.
    pub device: String,
    /// "Epson ET-2980 flatbed scanner".
    pub label: String,
}

fn run(args: &[String]) -> Result<Vec<u8>, String> {
    let out = Command::new("scanimage").args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Scanning needs SANE, and scanimage isn't installed. Install the sane-utils package (and sane-airscan for network scanners).".to_owned()
        } else {
            format!("Couldn't run scanimage: {e}")
        }
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if err.is_empty() { format!("scanimage failed ({})", out.status) } else { format!("The scanner said: {err}") });
    }
    Ok(out.stdout)
}

/// Read `scanimage -f '%d\t%v %m %t%n'`.
pub fn parse_devices(text: &str) -> Vec<Scanner> {
    text.lines()
        .filter_map(|l| {
            let (device, label) = l.split_once('\t')?;
            let device = device.trim();
            (!device.is_empty()).then(|| Scanner { device: device.to_owned(), label: label.split_whitespace().collect::<Vec<_>>().join(" ") })
        })
        .collect()
}

/// The scanners SANE can see. Network scanners can take a few seconds to answer.
pub fn list() -> Result<Vec<Scanner>, String> {
    let out = run(&["-f".into(), "%d\t%v %m %t%n".into()])?;
    Ok(parse_devices(&String::from_utf8_lossy(&out)))
}

/// Settings for this scanner beyond the basics, from what `scanimage -A` says its driver
/// offers: its own adjustments at neutral, 8 bits a channel, and the glass rather than a
/// document feeder.
pub fn neutral_options(help: &str) -> Vec<String> {
    let offers = |name: &str| help.lines().any(|l| l.trim_start().starts_with(&format!("--{name}")));
    let mut out = Vec::new();
    for name in ["brightness", "contrast"] {
        if offers(name) {
            out.push(format!("--{name}=0"));
        }
    }
    if offers("depth") {
        out.push("--depth=8".into());
    }
    if let Some(line) = help.lines().find(|l| l.trim_start().starts_with("--source "))
        && let Some(flatbed) = line.split(['|', ' ', '[', ']']).find(|s| s.eq_ignore_ascii_case("flatbed"))
    {
        out.push(format!("--source={flatbed}"));
    }
    out
}

/// The arguments for one scan.
pub fn scan_args(device: &str, extra: &[String]) -> Vec<String> {
    let mut a = vec!["-d".into(), device.to_owned(), "--mode=Color".into(), format!("--resolution={DPI}"), "--format=png".into()];
    a.extend(extra.iter().cloned());
    a
}

/// Scan the glass to a PNG file.
pub fn scan(device: &str, to: &Path) -> Result<(), String> {
    let help = run(&["-d".into(), device.to_owned(), "-A".into()]).map(|o| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
    let extra = neutral_options(&help);
    // Some drivers list settings they then refuse: try again with just the basics.
    let png = match run(&scan_args(device, &extra)) {
        Ok(png) => png,
        Err(_) if !extra.is_empty() => run(&scan_args(device, &[]))?,
        Err(e) => return Err(e),
    };
    if png.len() < 8 || !png.starts_with(b"\x89PNG") {
        return Err("The scanner sent nothing usable. Check it's on and the lid is closed, then try again.".into());
    }
    std::fs::write(to, png).map_err(|e| format!("Couldn't save the scan: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_device_list() {
        let text =
            "airscan:e0:EPSON ET-2980 Series\tEPSON ET-2980   Series eSCL network scanner\nepsonds:libusb:001:005\tEpson ET-2980 flatbed scanner\n\n";
        let s = parse_devices(text);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].device, "airscan:e0:EPSON ET-2980 Series");
        assert_eq!(s[0].label, "EPSON ET-2980 Series eSCL network scanner");
        assert_eq!(s[1].device, "epsonds:libusb:001:005");
    }

    #[test]
    fn turns_off_what_the_driver_offers() {
        let help = "Scan mode:\n    --mode Color|Gray [Color]\n    --resolution 75|150|300|600dpi [75]\n    --source Flatbed|ADF [Flatbed]\n    --brightness -100..100 [0]\n    --depth 8|16 [8]\n";
        assert_eq!(neutral_options(help), ["--brightness=0", "--depth=8", "--source=Flatbed"]);
        assert!(neutral_options("    --mode Color|Gray [Color]\n").is_empty());
        assert_eq!(
            scan_args("airscan:e0:x", &[]),
            ["-d", "airscan:e0:x", "--mode=Color", "--resolution=300", "--format=png"].map(String::from).to_vec()
        );
    }
}
