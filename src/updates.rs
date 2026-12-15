//! New versions: the app looks on GitHub for the latest release each time it starts, and
//! whenever you ask, and shows what's new. When you say so, it downloads the new version,
//! checks its signature and checksum, and installs it the way this copy was installed:
//! with install.sh, flatpak, or apt or pacman (which ask for your password through pkexec).
//! A copy built from source gets the steps instead.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const LATEST: &str = "https://api.github.com/repos/treeforjs/mtg-proxy-printer/releases/latest";
/// The largest download the app takes for an update.
const MAX_DOWNLOAD: u64 = 200 * 1024 * 1024;

/// This app's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The public key the releases are signed with (ID F72CAD80315B7C0B), as in
/// packaging/magiccraft-release.pub. An update is installed only when it's signed with it.
pub const RELEASE_KEY: &str = "RWQLfFsxgK0s92uKPs/C3yG3nBMHD/paUERQ4fhMirVVe+VlpeaiSBcL";

/// The key an update has to be signed with: the release key, or in the tests a throwaway one.
#[cfg(not(test))]
const SIGNING_KEY: &str = RELEASE_KEY;
#[cfg(test)]
const SIGNING_KEY: &str = tests::TEST_KEY;

/// Looking for new releases, kept with the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Updates {
    /// Don't look when the app starts.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

/// "v0.2.1" as numbers; None for a pre-release like "0.3.0-beta".
fn version(s: &str) -> Option<Vec<u64>> {
    s.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

/// Whether release `tag` is newer than version `current`.
pub fn is_newer(tag: &str, current: &str) -> bool {
    matches!((version(tag), version(current)), (Some(a), Some(b)) if a > b)
}

/// Seconds since 1970.
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A release on GitHub.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    /// "0.2.1".
    pub version: String,
    /// The release notes, in Markdown.
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
    /// The day it came out, "2026-12-20".
    pub date: String,
    /// Its downloads: file name and address.
    pub assets: Vec<(String, String)>,
}

impl Release {
    /// Whether it's newer than this app.
    pub fn is_newer(&self) -> bool {
        is_newer(&self.version, VERSION)
    }

    /// The download for `install` on this computer, if the release has one.
    pub fn asset_for(&self, install: &Install) -> Option<&(String, String)> {
        let arch = std::env::consts::ARCH;
        let deb_arch = match arch {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        };
        let wanted = |name: &str| match install {
            Install::Script { .. } | Install::Unknown => name.starts_with("magiccraft-") && name.ends_with(&format!("-{arch}-linux.tar.gz")),
            Install::Deb => name.starts_with("magiccraft_") && name.ends_with(&format!("_{deb_arch}.deb")),
            Install::Flatpak { .. } => name.ends_with(&format!("-{arch}.flatpak")),
            Install::Pacman { .. } => name.starts_with("magiccraft-bin-") && name.ends_with(&format!("-{arch}.pkg.tar.zst")),
            Install::Source => false,
        };
        self.assets.iter().find(|(name, _)| wanted(name))
    }

    fn sums_url(&self) -> Option<&str> {
        self.assets.iter().find(|(name, _)| name == "SHA256SUMS").map(|(_, url)| url.as_str())
    }

    /// The signature of its file `name`: `name.minisig`.
    fn signature_url(&self, name: &str) -> Option<&str> {
        let sig = format!("{name}.minisig");
        self.assets.iter().find(|(n, _)| *n == sig).map(|(_, url)| url.as_str())
    }
}

/// A release from GitHub's description of it.
pub fn parse_release(json: &serde_json::Value) -> Option<Release> {
    let text = |k: &str| json.get(k).and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    let version = text("tag_name").trim_start_matches('v').to_owned();
    if version.is_empty() {
        return None;
    }
    let assets = json
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    let name = x.get("name")?.as_str()?;
                    let url = x.get("browser_download_url")?.as_str()?;
                    Some((name.to_owned(), url.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    let date = text("published_at").chars().take(10).collect();
    Some(Release { version, notes: text("body"), page: text("html_url"), date, assets })
}

/// The latest release. MTGPP_RELEASE can name a file of GitHub's answer to use instead, to try
/// an update without one being out.
pub fn latest() -> Result<Release, String> {
    let json: serde_json::Value = if let Some(file) = std::env::var_os("MTGPP_RELEASE") {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("Couldn't read {}: {e}", Path::new(&file).display()))?;
        serde_json::from_str(&text).map_err(|e| e.to_string())?
    } else {
        let agent = crate::scryfall::https_agent(Duration::from_secs(10));
        let mut resp = agent.get(LATEST).header("Accept", "application/vnd.github+json").call().map_err(|e| format!("Couldn't reach GitHub: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub answered {}.", resp.status()));
        }
        resp.body_mut().read_json().map_err(|e| format!("GitHub's answer wasn't readable: {e}"))?
    };
    parse_release(&json).ok_or_else(|| "GitHub didn't say which release is the latest.".to_owned())
}

/// How this copy of the app was installed, which decides how it updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    /// By install.sh from a release download, into `prefix`, which you can write to: the app
    /// installs the new version over itself.
    Script {
        prefix: PathBuf,
    },
    /// From the .deb, with apt.
    Deb,
    /// By pacman, as `package`: magiccraft-bin, or magiccraft built from source.
    Pacman {
        package: String,
    },
    /// The Flatpak, installed for this user only or for everyone.
    Flatpak {
        user: bool,
    },
    /// Built from source and run from the build folder.
    Source,
    Unknown,
}

impl Install {
    /// How it was installed, in a few words: "the Flatpak".
    pub fn describe(&self) -> String {
        match self {
            Install::Script { prefix } => format!("installed in {}", prefix.display()),
            Install::Deb => "the .deb package".into(),
            Install::Pacman { package } => format!("the {package} pacman package"),
            Install::Flatpak { .. } => "the Flatpak".into(),
            Install::Source => "built from source".into(),
            Install::Unknown => "installed by hand".into(),
        }
    }

    /// Whether the app can install a new version (with your password, for apt and pacman).
    pub fn updates_itself(&self) -> bool {
        !matches!(self, Install::Source | Install::Unknown)
    }

    /// What updating does, or for a copy the app can't update, how to update it.
    pub fn how_to_update(&self) -> String {
        match self {
            Install::Script { prefix } => format!("Downloads it from GitHub, checks it, and installs it over this copy in {}.", prefix.display()),
            Install::Flatpak { .. } => "Downloads the new Flatpak, checks it, and installs it over this one.".into(),
            Install::Deb => "Downloads the new .deb, checks it, and installs it with apt, which asks for your password.".into(),
            Install::Pacman { package } if package == "magiccraft-bin" => {
                "Downloads the new magiccraft-bin package, checks it, and installs it with pacman, which asks for your password.".into()
            }
            Install::Pacman { package } => format!(
                "Downloads the new magiccraft-bin package, checks it, and installs it with pacman, which asks for your password. \
                 It takes the place of the {package} package built from source."
            ),
            Install::Source => "This copy was built from source: git pull, then packaging/install.sh, or cargo build --release.".into(),
            Install::Unknown => "Downloads the new version to your Downloads folder, to install the way you installed this one.".into(),
        }
    }

    /// The command that installs a download by hand, when the app couldn't.
    pub fn manual_command(&self, download: &Path) -> Option<String> {
        let p = download.display().to_string();
        let p = if p.contains(|c: char| c.is_whitespace() || c == '\'') { format!("\"{p}\"") } else { p };
        match self {
            Install::Deb => Some(format!("sudo apt install {p}")),
            Install::Pacman { .. } => Some(format!("sudo pacman -U {p}")),
            Install::Script { prefix } => Some(format!("tar -xzf {p} && PREFIX={} magiccraft-*/install.sh --no-udev", prefix.display())),
            Install::Flatpak { user } => Some(format!("flatpak install {} {p}", if *user { "--user" } else { "--system" })),
            Install::Source | Install::Unknown => None,
        }
    }
}

/// What's known about the computer, to tell how the app was installed.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// /.flatpak-info, inside a Flatpak.
    pub flatpak_info: Option<String>,
    /// dpkg has a package called magiccraft.
    pub deb: bool,
    /// The pacman package installed: magiccraft or magiccraft-bin.
    pub pacman: Option<String>,
    /// The folder the program is in can be written to.
    pub writable: bool,
    /// install.sh's desktop entry is beside it, in share/applications.
    pub desktop_entry: bool,
}

/// How the program at `exe` was installed.
pub fn classify(exe: &Path, facts: &Facts) -> Install {
    if let Some(info) = &facts.flatpak_info {
        let system = info.lines().any(|l| l.trim().strip_prefix("app-path=").is_some_and(|p| p.starts_with("/var/") || p.starts_with("/usr/")));
        return Install::Flatpak { user: !system };
    }
    let path = exe.to_string_lossy();
    if path.contains("/target/release/") || path.contains("/target/debug/") {
        return Install::Source;
    }
    if exe.starts_with("/usr") && facts.deb {
        return Install::Deb;
    }
    if exe.starts_with("/usr")
        && let Some(package) = &facts.pacman
    {
        return Install::Pacman { package: package.clone() };
    }
    match exe.parent().filter(|bin| bin.file_name().is_some_and(|n| n == "bin")).and_then(Path::parent) {
        Some(prefix) if facts.writable && facts.desktop_entry => Install::Script { prefix: prefix.to_path_buf() },
        _ => Install::Unknown,
    }
}

/// How this copy of the app was installed.
pub fn detect() -> Install {
    let Ok(exe) = std::env::current_exe() else { return Install::Unknown };
    // pacman keeps "magiccraft-0.2.0-1" or "magiccraft-bin-0.2.0-1".
    let pacman = std::fs::read_dir("/var/lib/pacman/local").ok().and_then(|entries| {
        entries.flatten().find_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let rest = n.strip_prefix("magiccraft-")?;
            if rest.starts_with("bin-") {
                Some("magiccraft-bin".to_owned())
            } else {
                rest.starts_with(|c: char| c.is_ascii_digit()).then(|| "magiccraft".to_owned())
            }
        })
    });
    let bin = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let facts = Facts {
        flatpak_info: std::fs::read_to_string("/.flatpak-info").ok(),
        deb: Path::new("/var/lib/dpkg/info/magiccraft.list").exists(),
        pacman,
        writable: writable(&bin),
        desktop_entry: bin.parent().is_some_and(|p| p.join("share/applications/magiccraft.desktop").exists()),
    };
    classify(&exe, &facts)
}

/// Whether files can be made in `dir`.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".magiccraft-write-{}", std::process::id()));
    let ok = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Where downloads go: the Downloads folder the desktop names, or ~/Downloads, or home.
pub fn downloads_dir() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    let named = std::fs::read_to_string(config.join("user-dirs.dirs")).ok().and_then(|t| {
        t.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"').replace("$HOME", &home.to_string_lossy()))
    });
    let dir = named.map(PathBuf::from).filter(|d| d.is_dir()).or_else(|| Some(home.join("Downloads")).filter(|d| d.is_dir()));
    Some(dir.unwrap_or(home))
}

/// The SHA-256 of `bytes`, in hex.
pub fn sha256(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Check `bytes`, the file `name`, against a release's SHA256SUMS.
pub fn check_sum(sums: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    let listed = sums.lines().find_map(|l| {
        let (sum, file) = l.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| sum.trim().to_ascii_lowercase())
    });
    match listed {
        Some(sum) if sum == sha256(bytes) => Ok(()),
        Some(_) => Err(format!("{name} didn't download whole: its checksum doesn't match. Try again.")),
        None => Err(format!("The release doesn't list a checksum for {name}, so it can't be checked.")),
    }
}

/// Said when a download fails its signature check.
const NOT_KEPT: &str = "It wasn't saved or installed.";

/// What a release's signature of its file `name` says it's for, as release.yml signs it:
/// "MagicCraft 0.3.0 magiccraft-0.3.0-x86_64-linux.tar.gz".
pub fn signed_as(version: &str, name: &str) -> String {
    format!("MagicCraft {version} {name}")
}

/// Check `bytes`, MagicCraft `version`'s file `name`, against `signature`, its .minisig: that
/// the release key signed it, and signed it as that version's file of that name, so an older
/// release's file, or another file, can't be passed off as it.
pub fn check_signature(signature: &str, version: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    check_signed_with(SIGNING_KEY, signature, version, name, bytes)
}

fn check_signed_with(key: &str, signature: &str, version: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    use minisign_verify::{Error, PublicKey, Signature};
    let key = PublicKey::from_base64(key).map_err(|e| format!("The release key can't be read ({e}), so {name} can't be checked. {NOT_KEPT}"))?;
    let sig = Signature::decode(signature).map_err(|e| format!("The signature of {name} can't be read ({e}), so it can't be checked. {NOT_KEPT}"))?;
    match key.verify(bytes, &sig, false) {
        Ok(()) => {}
        Err(Error::UnexpectedKeyId) => return Err(format!("{name} is signed with another key, not this project's. {NOT_KEPT}")),
        Err(_) => return Err(format!("{name} doesn't match its signature, so it isn't the file this project released. {NOT_KEPT}")),
    }
    // The comment is signed along with the file, so it's read only once the signature checks out.
    let expected = signed_as(version, name);
    let comment = sig.trusted_comment();
    if comment != expected {
        return Err(format!("{name} is signed as \"{comment}\", not as \"{expected}\": it's an older release's file, or another one. {NOT_KEPT}"));
    }
    Ok(())
}

/// Download the release's file `asset` into `dir`, checked against the release's checksums and
/// its signature. `progress` gets the bytes so far and the total, when known.
pub fn download(release: &Release, asset: &(String, String), dir: &Path, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<PathBuf, String> {
    let (name, url) = asset;
    let agent = crate::scryfall::https_agent(Duration::from_secs(600));
    let sums_url = release.sums_url().ok_or("The release has no SHA256SUMS to check the download against.")?;
    let sig_url = release.signature_url(name).ok_or_else(|| {
        format!(
            "{name} isn't signed: MagicCraft {} has no {name}.minisig, so there's no telling it comes from this project. {NOT_KEPT}",
            release.version
        )
    })?;
    let get = |url: &str| -> Result<ureq::http::Response<ureq::Body>, String> {
        let resp = agent.get(url).call().map_err(|e| format!("Couldn't download {name}: {e}"))?;
        if resp.status().is_success() { Ok(resp) } else { Err(format!("Couldn't download {name}: GitHub answered {}.", resp.status())) }
    };
    let sums = get(sums_url)?.body_mut().with_config().limit(64 * 1024).read_to_string().map_err(|e| format!("Couldn't read the checksums: {e}"))?;
    let signature = get(sig_url)?
        .body_mut()
        .with_config()
        .limit(16 * 1024)
        .read_to_string()
        .map_err(|e| format!("Couldn't read the signature of {name}: {e}"))?;
    let resp = get(url)?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let mut reader = resp.into_body().into_with_config().limit(MAX_DOWNLOAD).reader();
    let mut bytes = Vec::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("Couldn't download {name}: {e}"))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(buf.get(..n).unwrap_or_default());
        progress(bytes.len() as u64, total);
    }
    check_sum(&sums, name, &bytes)?;
    check_signature(&signature, &release.version, name, &bytes)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't make {}: {e}", dir.display()))?;
    let path = dir.join(name);
    let tmp = path.with_extension("part");
    std::fs::File::create(&tmp).and_then(|mut f| f.write_all(&bytes)).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
    Ok(path)
}

/// Run a command, and say what went wrong if it failed.
fn run(mut cmd: std::process::Command, what: &str) -> Result<(), String> {
    let out = cmd.output().map_err(|e| format!("Couldn't {what}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
    Err(if last.is_empty() { format!("Couldn't {what} ({}).", out.status) } else { format!("Couldn't {what}: {last}") })
}

/// Install a release tarball over the copy in `prefix`, with the install.sh inside it. The udev
/// rule is left as it is, so nothing asks for a password.
pub fn install_tarball(tarball: &Path, prefix: &Path) -> Result<(), String> {
    let work = tarball.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("Couldn't make {}: {e}", work.display()))?;
    let mut tar = std::process::Command::new("tar");
    tar.arg("-xzf").arg(tarball).arg("-C").arg(&work);
    run(tar, "unpack the download")?;
    let script = std::fs::read_dir(&work)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path().join("install.sh"))
        .find(|p| p.is_file())
        .ok_or("The download has no install.sh in it.")?;
    let mut install = std::process::Command::new("bash");
    install.arg(&script).arg("--no-udev").env("PREFIX", prefix);
    let done = run(install, "install the new version");
    let _ = std::fs::remove_dir_all(&work);
    done
}

/// Install a Flatpak bundle over this one, with flatpak on the system.
pub fn install_flatpak(bundle: &Path, user: bool) -> Result<(), String> {
    let mut cmd = crate::host::command("flatpak");
    // --reinstall puts it in place of the one installed; your projects and settings stay.
    cmd.args(["install", "--noninteractive", "-y", "--reinstall", if user { "--user" } else { "--system" }, "--bundle"]).arg(bundle);
    run(cmd, "install the new version")
}

/// What updating did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The new version is installed, ready for a restart.
    Installed,
    /// The new version is downloaded here, for you to install.
    Downloaded(PathBuf),
}

/// Get `release` the way this copy was installed: install it over this one where the app can,
/// or download it. `progress` gets a status line and, when known, how far along.
pub fn apply(release: &Release, install: &Install, progress: &mut dyn FnMut(String, Option<f32>)) -> Result<Outcome, String> {
    let asset = release.asset_for(install).ok_or_else(|| match install {
        Install::Source => install.how_to_update(),
        _ => format!("MagicCraft {} has no download for this computer ({}).", release.version, std::env::consts::ARCH),
    })?;
    // What the app installs by itself waits in the cache; what you might install yourself goes
    // where you'll find it.
    let dir = match install {
        Install::Script { .. } | Install::Flatpak { .. } => crate::paths::cache_dir().map(|d| d.join("updates")),
        _ => downloads_dir(),
    };
    let dir = dir.ok_or("There's no folder to download it to: HOME isn't set.")?;
    let mb = |b: u64| b as f64 / 1_000_000.0;
    let path = download(release, asset, &dir, &mut |done, total| {
        let of = total.map(|t| format!(" of {:.1}", mb(t))).unwrap_or_default();
        progress(format!("Downloading {}: {:.1}{of} MB", asset.0, mb(done)), total.map(|t| done as f32 / t.max(1) as f32));
    })?;
    progress(format!("Installing MagicCraft {}", release.version), None);
    let installed = match install {
        Install::Script { prefix } => install_tarball(&path, prefix),
        Install::Flatpak { user } => install_flatpak(&path, *user),
        Install::Deb | Install::Pacman { .. } if !has_pkexec() => return Ok(Outcome::Downloaded(path)),
        Install::Deb => as_root(&["apt-get", "install", "-y"], &path),
        Install::Pacman { package } => {
            // --ask=4 says yes to replacing a magiccraft package built from source.
            let args: &[&str] =
                if package == "magiccraft-bin" { &["pacman", "-U", "--noconfirm"] } else { &["pacman", "-U", "--noconfirm", "--ask=4"] };
            as_root(args, &path)
        }
        Install::Source | Install::Unknown => return Ok(Outcome::Downloaded(path)),
    };
    match installed {
        Ok(()) => {
            let _ = std::fs::remove_file(&path);
            Ok(Outcome::Installed)
        }
        // A package you can still install yourself, from where it's kept.
        Err(e) if matches!(install, Install::Deb | Install::Pacman { .. }) => Err(format!("{e} The download is saved as {}.", path.display())),
        Err(e) => Err(e),
    }
}

/// Whether pkexec is there to ask for the password to install a package.
fn has_pkexec() -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|d| d.join("pkexec").is_file()))
}

/// Run `args` and `file` as root through pkexec, which asks for your password.
fn as_root(args: &[&str], file: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new("pkexec");
    cmd.args(args).arg(file);
    run(cmd, "install the new version")
}

/// A block of release notes: the Markdown the changelog is written in, read simply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(String),
    Bullet(String),
    Paragraph(String),
}

/// Release notes as headings, bullets and paragraphs, with the Markdown marks taken out.
pub fn note_blocks(notes: &str) -> Vec<Block> {
    let plain = |s: &str| -> String {
        // [text](link) to text, and no bold or code marks.
        let mut out = String::new();
        let mut rest = s;
        while let Some(open) = rest.find('[') {
            let Some(mid) = rest.get(open..).and_then(|r| r.find("](")).map(|m| open + m) else { break };
            let Some(close) = rest.get(mid..).and_then(|r| r.find(')')).map(|c| mid + c) else { break };
            out.push_str(rest.get(..open).unwrap_or_default());
            out.push_str(rest.get(open + 1..mid).unwrap_or_default());
            rest = rest.get(close + 1..).unwrap_or_default();
        }
        out.push_str(rest);
        out.replace("**", "").replace('`', "")
    };
    let mut blocks: Vec<Block> = Vec::new();
    let mut joining = false;
    for line in notes.lines() {
        let t = line.trim();
        if t.is_empty() {
            joining = false;
            continue;
        }
        if let Some(h) = t.strip_prefix('#') {
            blocks.push(Block::Heading(plain(h.trim_start_matches('#').trim())));
            joining = false;
        } else if let Some(b) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            blocks.push(Block::Bullet(plain(b)));
            joining = true;
        } else if joining && let Some(Block::Bullet(b) | Block::Paragraph(b)) = blocks.last_mut() {
            b.push(' ');
            b.push_str(&plain(t));
        } else {
            blocks.push(Block::Paragraph(plain(t)));
            joining = true;
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_releases_are_offered() {
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.9", "0.2.0"));
        assert!(!is_newer("v0.3.0-beta", "0.2.0"), "pre-releases aren't offered");
        // Settings saved when the app looked once a day still read.
        let old: Updates = serde_json::from_str(r#"{"checked": 1765600000, "told": "0.2.0"}"#).unwrap();
        assert_eq!(old, Updates::default());
    }

    fn release() -> Release {
        let json = serde_json::json!({
            "tag_name": "v9.1.0",
            "html_url": "https://github.com/treeforjs/mtg-proxy-printer/releases/tag/v9.1.0",
            "published_at": "2026-12-20T10:00:00Z",
            "body": "### Cards\n\n- **Make a card** draws a playtest card, with\n  a preview.\n- See [the guide](https://x.y/z) and `make-card`.\n\nThanks!",
            "assets": [
                {"name": "magiccraft-9.1.0-x86_64-linux.tar.gz", "browser_download_url": "https://dl/t"},
                {"name": "magiccraft_9.1.0-1_amd64.deb", "browser_download_url": "https://dl/d"},
                {"name": "magiccraft-9.1.0-x86_64.flatpak", "browser_download_url": "https://dl/f"},
                {"name": "magiccraft-bin-9.1.0-1-x86_64.pkg.tar.zst", "browser_download_url": "https://dl/p"},
                {"name": "SHA256SUMS", "browser_download_url": "https://dl/s"},
                {"name": "magiccraft-9.1.0-x86_64-linux.tar.gz.minisig", "browser_download_url": "https://dl/t.minisig"},
                {"name": "magiccraft_9.1.0-1_amd64.deb.minisig", "browser_download_url": "https://dl/d.minisig"},
                {"name": "magiccraft-9.1.0-x86_64.flatpak.minisig", "browser_download_url": "https://dl/f.minisig"},
                {"name": "magiccraft-bin-9.1.0-1-x86_64.pkg.tar.zst.minisig", "browser_download_url": "https://dl/p.minisig"},
                {"name": "SHA256SUMS.minisig", "browser_download_url": "https://dl/s.minisig"}
            ]
        });
        parse_release(&json).unwrap()
    }

    #[test]
    fn a_release_reads_with_its_downloads_and_notes() {
        let r = release();
        assert_eq!((r.version.as_str(), r.date.as_str()), ("9.1.0", "2026-12-20"));
        assert!(r.is_newer());
        if std::env::consts::ARCH == "x86_64" {
            let name = |i: &Install| r.asset_for(i).map(|(n, _)| n.as_str());
            assert_eq!(name(&Install::Script { prefix: "/p".into() }), Some("magiccraft-9.1.0-x86_64-linux.tar.gz"));
            assert_eq!(name(&Install::Deb), Some("magiccraft_9.1.0-1_amd64.deb"));
            assert_eq!(name(&Install::Flatpak { user: true }), Some("magiccraft-9.1.0-x86_64.flatpak"));
            assert_eq!(name(&Install::Pacman { package: "magiccraft".into() }), Some("magiccraft-bin-9.1.0-1-x86_64.pkg.tar.zst"));
            assert_eq!(name(&Install::Source), None);
        }
        assert_eq!(r.sums_url(), Some("https://dl/s"));
        assert_eq!(r.signature_url("magiccraft_9.1.0-1_amd64.deb"), Some("https://dl/d.minisig"));
        assert_eq!(
            note_blocks(&r.notes),
            [
                Block::Heading("Cards".into()),
                Block::Bullet("Make a card draws a playtest card, with a preview.".into()),
                Block::Bullet("See the guide and make-card.".into()),
                Block::Paragraph("Thanks!".into()),
            ]
        );
    }

    #[test]
    fn the_way_it_was_installed_decides_how_it_updates() {
        let facts = |f: &dyn Fn(&mut Facts)| {
            let mut x = Facts::default();
            f(&mut x);
            x
        };
        let script = facts(&|f| {
            f.writable = true;
            f.desktop_entry = true;
        });
        assert_eq!(classify(Path::new("/home/a/.local/bin/magiccraft"), &script), Install::Script { prefix: "/home/a/.local".into() });
        assert_eq!(classify(Path::new("/home/a/.local/bin/magiccraft"), &Facts::default()), Install::Unknown, "not writable");
        assert_eq!(classify(Path::new("/usr/bin/magiccraft"), &facts(&|f| f.deb = true)), Install::Deb);
        assert_eq!(
            classify(Path::new("/usr/bin/magiccraft"), &facts(&|f| f.pacman = Some("magiccraft-bin".into()))),
            Install::Pacman { package: "magiccraft-bin".into() }
        );
        assert_eq!(classify(Path::new("/home/a/src/magiccraft/target/release/magiccraft"), &script), Install::Source);
        let user = "[Application]\nname=io.github.treeforjs.MagicCraft\n[Instance]\napp-path=/home/a/.local/share/flatpak/app/x\n";
        assert_eq!(classify(Path::new("/app/bin/magiccraft"), &facts(&|f| f.flatpak_info = Some(user.into()))), Install::Flatpak { user: true });
        let system = "[Instance]\napp-path=/var/lib/flatpak/app/x\n";
        assert_eq!(classify(Path::new("/app/bin/magiccraft"), &facts(&|f| f.flatpak_info = Some(system.into()))), Install::Flatpak { user: false });
    }

    #[test]
    fn downloads_are_checked_against_the_checksums() {
        let bytes = b"hello";
        let sums = format!("{}  magiccraft.tar.gz\nabc  other\n", sha256(bytes));
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert!(check_sum(&sums, "magiccraft.tar.gz", bytes).is_ok());
        assert!(check_sum(&sums, "magiccraft.tar.gz", b"hellp").unwrap_err().contains("doesn't match"));
        assert!(check_sum(&sums, "missing", bytes).unwrap_err().contains("doesn't list"));
    }

    // A throwaway key pair made with minisign 0.11 for these tests, its secret key thrown away
    // once it had signed SIGNED: in the tests, updates have to be signed with it, not with the
    // release key. ANOTHER_KEY's signature is from a second throwaway key.
    pub(super) const TEST_KEY: &str = "RWSAQRyMTCw7c3819wCzbHFpbHMA7/vDegY5I2wVaMfY5m/1M6b1HwWv";
    const SIGNED: &[u8] = b"a download, for testing\n";
    const TARBALL: &str = "magiccraft-9.1.0-x86_64-linux.tar.gz";
    const GOOD: &str = "untrusted comment: signature from minisign secret key
RUSAQRyMTCw7cw3FHVG3NalZPUflu2NbVYZEwKm2PIlSXskacgiPj/cay/kHYD7PgCRR3ljwPeKYstF/a9cRmQ/17WY6Ja8PUAA=
trusted comment: MagicCraft 9.1.0 magiccraft-9.1.0-x86_64-linux.tar.gz
K/IJnpB5M8Pq+gczkE0JmPZwy6I2VmsLQvTu/mupbKBHxqmr2lLUpR/ctYlFRLTeqc0lmExhEZFHhnbVRAVICg==
";
    const OLDER: &str = "untrusted comment: signature from minisign secret key
RUSAQRyMTCw7cw3FHVG3NalZPUflu2NbVYZEwKm2PIlSXskacgiPj/cay/kHYD7PgCRR3ljwPeKYstF/a9cRmQ/17WY6Ja8PUAA=
trusted comment: MagicCraft 9.0.0 magiccraft-9.0.0-x86_64-linux.tar.gz
j1dCufHzzG5cLxI3efokG6+m9LMWXdr3cetwDQPu8xev8QZT+a9xd1XIYtLzfRWr/pbMTGn+KoBJdVApH7BtBQ==
";
    const OTHER_FILE: &str = "untrusted comment: signature from minisign secret key
RUSAQRyMTCw7cw3FHVG3NalZPUflu2NbVYZEwKm2PIlSXskacgiPj/cay/kHYD7PgCRR3ljwPeKYstF/a9cRmQ/17WY6Ja8PUAA=
trusted comment: MagicCraft 9.1.0 magiccraft_9.1.0-1_amd64.deb
WwFadRPm3Rg39+5HP3Bw9ssBGld32+gE5Hj4oakvJf1AfOWNb/JElGERMQKg5Hv/75pzJvwDO3sssRh1CHyfBQ==
";
    const ANOTHER_KEY: &str = "untrusted comment: signature from minisign secret key
RURdK0ktNDXqY7JyWkISH6vTHUN9grGCtcR+mjC3IwlTqIiQntM3Z93LDnzcoq5xj6579wR4yumqhoe5LON8Mzi07X/msN30Vgw=
trusted comment: MagicCraft 9.1.0 magiccraft-9.1.0-x86_64-linux.tar.gz
cFwbCQVhE6tj2iil7/CPt2dTTVKAAX+w90BdE8CGHtnTDDHA7W2hf1kNpvY5txxA9RJCBXat31GBenNa9D/eAw==
";

    /// A minisign key's ID, as minisign shows it: bytes 2 to 10 of the key, the last first.
    fn key_id(key: &str) -> String {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(key).unwrap();
        bytes[2..10].iter().rev().map(|b| format!("{b:02X}")).collect()
    }

    #[test]
    fn the_release_key_is_the_one_in_packaging() {
        let file = include_str!("../packaging/magiccraft-release.pub");
        assert_eq!(file.lines().collect::<Vec<_>>(), ["untrusted comment: minisign public key: F72CAD80315B7C0B", RELEASE_KEY]);
        assert_eq!(key_id(RELEASE_KEY), "F72CAD80315B7C0B");
        assert!(minisign_verify::PublicKey::from_base64(RELEASE_KEY).is_ok());
        assert_eq!(key_id(TEST_KEY), "733B2C4C8C1C4180");
        assert_ne!(SIGNING_KEY, RELEASE_KEY, "the tests sign with a key of their own");
    }

    #[test]
    fn downloads_are_checked_against_their_signature() {
        assert_eq!(signed_as("9.1.0", TARBALL), "MagicCraft 9.1.0 magiccraft-9.1.0-x86_64-linux.tar.gz");
        assert_eq!(check_signature(GOOD, "9.1.0", TARBALL, SIGNED), Ok(()));
        assert_eq!(check_signature(&GOOD.replace('\n', "\r\n"), "9.1.0", TARBALL, SIGNED), Ok(()), "with Windows line ends");
        let refused = |sig: &str, version: &str, name: &str, bytes: &[u8]| {
            let e = check_signature(sig, version, name, bytes).unwrap_err();
            assert!(e.ends_with(NOT_KEPT), "{e}");
            e
        };
        // A changed file.
        let e = refused(GOOD, "9.1.0", TARBALL, b"a download, for testinf\n");
        assert_eq!(e, format!("{TARBALL} doesn't match its signature, so it isn't the file this project released. {NOT_KEPT}"));
        // Signed with another key, or a test signature checked against the release key.
        let e = refused(ANOTHER_KEY, "9.1.0", TARBALL, SIGNED);
        assert_eq!(e, format!("{TARBALL} is signed with another key, not this project's. {NOT_KEPT}"));
        assert_eq!(check_signed_with(RELEASE_KEY, GOOD, "9.1.0", TARBALL, SIGNED), Err(e));
        // Signed properly, but as an older release's file, or as another file of this one.
        let e = refused(OLDER, "9.1.0", TARBALL, SIGNED);
        assert_eq!(
            e,
            format!(
                "{TARBALL} is signed as \"MagicCraft 9.0.0 magiccraft-9.0.0-x86_64-linux.tar.gz\", not as \
                 \"MagicCraft 9.1.0 magiccraft-9.1.0-x86_64-linux.tar.gz\": it's an older release's file, or another one. {NOT_KEPT}"
            )
        );
        assert!(refused(OTHER_FILE, "9.1.0", TARBALL, SIGNED).contains("signed as \"MagicCraft 9.1.0 magiccraft_9.1.0-1_amd64.deb\""));
        assert!(refused(GOOD, "9.2.0", "magiccraft-9.2.0-x86_64-linux.tar.gz", SIGNED).contains("signed as \"MagicCraft 9.1.0 "));
        assert!(refused(GOOD, "9.1.0", "magiccraft-9.1.0-aarch64-linux.tar.gz", SIGNED).contains("signed as"));
        // The trusted comment is signed too, so it can't be changed to say another version.
        let forged = OLDER.replace("MagicCraft 9.0.0 magiccraft-9.0.0", "MagicCraft 9.1.0 magiccraft-9.1.0");
        assert!(refused(&forged, "9.1.0", TARBALL, SIGNED).contains("doesn't match its signature"));
        // Not a signature at all.
        assert!(refused("", "9.1.0", TARBALL, SIGNED).starts_with(&format!("The signature of {TARBALL} can't be read")));
        assert!(refused("<html>Not Found</html>", "9.1.0", TARBALL, SIGNED).contains("can't be read"));
    }

    #[test]
    fn a_download_without_a_signature_is_refused_before_it_starts() {
        let mut r = release();
        r.assets.retain(|(name, _)| !name.ends_with(".minisig"));
        let asset = (TARBALL.to_owned(), "https://dl/t".to_owned());
        let dir = std::env::temp_dir().join(format!("magiccraft-unsigned-{}", std::process::id()));
        let e = download(&r, &asset, &dir, &mut |_, _| panic!("nothing should be downloaded")).unwrap_err();
        assert_eq!(
            e,
            format!(
                "{TARBALL} isn't signed: MagicCraft 9.1.0 has no {TARBALL}.minisig, so there's no telling it comes from this project. {NOT_KEPT}"
            )
        );
        assert!(!dir.exists());
    }
}
