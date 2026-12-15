//! Scanning through SANE's `scanimage` command, made the same way every time: colour, 300 dpi,
//! the most bits per colour the driver gives (16 where it can), and the scanner's own
//! brightness and contrast left at neutral where its driver offers them, so scans of colour
//! charts can be compared. Drawings to trace are scanned the same way at the resolution
//! asked for, with 8 bits per colour, which is plenty for them.

use std::path::Path;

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
    let out = crate::host::run("scanimage", args, None).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "Scanning needs SANE, and scanimage isn't installed. Install sane-utils (Debian, Ubuntu), sane-backends (Fedora) or sane (Arch), and sane-airscan for network scanners.".to_owned()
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

/// The most bits per colour a driver offers, from its `--depth` line in `scanimage -A`
/// ("--depth 1|8|16 [8]"), up to 16.
pub fn deepest(help: &str) -> Option<u32> {
    let line = help.lines().find(|l| l.trim_start().starts_with("--depth "))?;
    let choices = line.trim_start().trim_start_matches("--depth").split('[').next().unwrap_or("");
    choices.split(['|', ' ', '.']).filter_map(|s| s.trim().parse::<u32>().ok()).filter(|d| *d <= 16).max()
}

/// Settings for this scanner beyond the basics, from what `scanimage -A` says its driver
/// offers: its own adjustments at neutral, the most bits per colour, and the glass rather than
/// a document feeder.
pub fn neutral_options(help: &str) -> Vec<String> {
    let offers = |name: &str| help.lines().any(|l| l.trim_start().starts_with(&format!("--{name}")));
    let mut out = Vec::new();
    for name in ["brightness", "contrast"] {
        if offers(name) {
            out.push(format!("--{name}=0"));
        }
    }
    if let Some(depth) = deepest(help) {
        out.push(format!("--depth={depth}"));
    }
    if let Some(line) = help.lines().find(|l| l.trim_start().starts_with("--source "))
        && let Some(flatbed) = line.split(['|', ' ', '[', ']']).find(|s| s.eq_ignore_ascii_case("flatbed"))
    {
        out.push(format!("--source={flatbed}"));
    }
    out
}

/// Settings for scanning a drawing: as for colour, but 8 bits per colour where the driver
/// offers a choice, as a drawing needs no more and a page at 600 dpi is big enough already.
pub fn drawing_options(help: &str) -> Vec<String> {
    neutral_options(help).into_iter().map(|o| if o.starts_with("--depth=") { "--depth=8".to_owned() } else { o }).collect()
}

/// The arguments for one scan.
pub fn scan_args(device: &str, extra: &[String]) -> Vec<String> {
    scan_args_at(device, DPI, extra)
}

/// The arguments for one scan at `dpi` pixels to the inch.
pub fn scan_args_at(device: &str, dpi: u32, extra: &[String]) -> Vec<String> {
    let mut a = vec!["-d".into(), device.to_owned(), "--mode=Color".into(), format!("--resolution={dpi}"), "--format=png".into()];
    a.extend(extra.iter().cloned());
    a
}

/// Bits per colour of a PNG, from its header.
pub fn png_bits(png: &[u8]) -> Option<u8> {
    (png.starts_with(b"\x89PNG") && png.get(12..16) == Some(b"IHDR".as_slice())).then(|| png.get(24).copied()).flatten()
}

/// What to try, best first: everything the driver offers; the same at 8 bits (some drivers
/// list 16 and then refuse it); and just the basics.
pub fn attempts(extra: &[String]) -> Vec<Vec<String>> {
    let mut out = vec![extra.to_vec()];
    let eight: Vec<String> = extra.iter().map(|o| if o.starts_with("--depth=") { "--depth=8".to_owned() } else { o.clone() }).collect();
    if eight != extra {
        out.push(eight);
    }
    if !extra.is_empty() {
        out.push(Vec::new());
    }
    out
}

/// Scan the glass to a PNG file. Returns the bits per colour it was made with.
pub fn scan(device: &str, to: &Path) -> Result<u8, String> {
    scan_with(device, to, DPI, neutral_options)
}

/// Scan a drawing on the glass to a PNG file at `dpi` pixels to the inch.
pub fn scan_drawing(device: &str, to: &Path, dpi: u32) -> Result<u8, String> {
    scan_with(device, to, dpi, drawing_options)
}

fn scan_with(device: &str, to: &Path, dpi: u32, options: fn(&str) -> Vec<String>) -> Result<u8, String> {
    let help = run(&["-d".into(), device.to_owned(), "-A".into()]).map(|o| String::from_utf8_lossy(&o).into_owned()).unwrap_or_default();
    let mut last = Err("The scanner sent nothing usable.".to_owned());
    for extra in attempts(&options(&help)) {
        last = run(&scan_args_at(device, dpi, &extra));
        if last.is_ok() {
            break;
        }
    }
    let png = last?;
    let Some(bits) = png_bits(&png) else {
        return Err("The scanner sent nothing usable. Check it's on and the lid is closed, then try again.".into());
    };
    std::fs::write(to, png).map_err(|e| format!("Couldn't save the scan: {e}"))?;
    Ok(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_bits_a_png_has() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0".to_vec();
        png.extend([16u8, 2, 0, 0, 0]);
        assert_eq!(png_bits(&png), Some(16));
        assert_eq!(png_bits(b"GIF89a"), None);
    }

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
        assert_eq!(neutral_options(help), ["--brightness=0", "--depth=16", "--source=Flatbed"]);
        assert_eq!(deepest("    --depth 1|8|16|24 [8]\n"), Some(16));
        assert_eq!(deepest("    --depth 8 [8]\n"), Some(8));
        assert_eq!(deepest("    --mode Color\n"), None);
        let extra = neutral_options(help);
        let tries = attempts(&extra);
        assert_eq!(tries.len(), 3);
        assert!(tries[1].contains(&"--depth=8".to_owned()) && tries[2].is_empty());
        assert_eq!(attempts(&[]), vec![Vec::<String>::new()]);
        assert!(neutral_options("    --mode Color|Gray [Color]\n").is_empty());
        assert_eq!(
            scan_args("airscan:e0:x", &[]),
            ["-d", "airscan:e0:x", "--mode=Color", "--resolution=300", "--format=png"].map(String::from).to_vec()
        );
    }

    #[test]
    fn drawings_are_scanned_at_the_resolution_asked_with_8_bits() {
        let help =
            "    --resolution 75|150|300|600|1200dpi [75]\n    --source Flatbed|ADF [Flatbed]\n    --contrast -100..100 [0]\n    --depth 8|16 [8]\n";
        assert_eq!(drawing_options(help), ["--contrast=0", "--depth=8", "--source=Flatbed"]);
        assert!(drawing_options("    --mode Color|Gray [Color]\n").is_empty());
        assert_eq!(
            scan_args_at("epsonds:libusb:001:005", 600, &["--depth=8".to_owned()]),
            ["-d", "epsonds:libusb:001:005", "--mode=Color", "--resolution=600", "--format=png", "--depth=8"].map(String::from).to_vec()
        );
    }
}
