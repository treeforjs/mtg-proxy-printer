//! New releases: the app looks on GitHub at most once a day and says when there's a release
//! newer than itself. Settings can turn it off.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Where a new release's notes and downloads are.
pub const RELEASES_PAGE: &str = "https://github.com/treeforjs/mtg-proxy-printer/releases/latest";
const LATEST: &str = "https://api.github.com/repos/treeforjs/mtg-proxy-printer/releases/latest";
/// How long between looks, in seconds.
const EVERY: u64 = 24 * 60 * 60;

/// Looking for new releases, kept with the settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Updates {
    /// Don't look.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// When the app last looked, in seconds since 1970.
    pub checked: u64,
    /// The newest release it has told you about, so it says so once.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub told: String,
}

impl Updates {
    /// Whether it's time to look again.
    pub fn due(&self, now: u64) -> bool {
        !self.off && now.saturating_sub(self.checked) >= EVERY
    }

    /// Whether `latest` is worth telling you about: newer than this app, and not told already.
    pub fn worth_telling(&self, latest: &str) -> bool {
        is_newer(latest, env!("CARGO_PKG_VERSION")) && self.told != latest
    }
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

/// The latest release's version, like "0.2.1".
pub fn latest() -> Result<String, String> {
    let agent = crate::scryfall::https_agent(Duration::from_secs(10));
    let mut resp = agent.get(LATEST).header("Accept", "application/vnd.github+json").call().map_err(|e| format!("Couldn't reach GitHub: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub answered {}", resp.status()));
    }
    let body: serde_json::Value = resp.body_mut().read_json().map_err(|e| format!("GitHub's answer wasn't readable: {e}"))?;
    let tag = body.get("tag_name").and_then(serde_json::Value::as_str).ok_or("GitHub didn't say which release is the latest.")?;
    Ok(tag.trim_start_matches('v').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_releases_are_told_once() {
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(is_newer("0.10.0", "0.9.3"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.1.9", "0.2.0"));
        assert!(!is_newer("v0.3.0-beta", "0.2.0"), "pre-releases aren't offered");
        let mut u = Updates::default();
        assert!(u.due(EVERY) && !u.due(0));
        u.checked = 100;
        assert!(!u.due(100 + EVERY - 1) && u.due(100 + EVERY));
        u.off = true;
        assert!(!u.due(u64::MAX));
        assert!(u.worth_telling("999.0.0"));
        u.told = "999.0.0".into();
        assert!(!u.worth_telling("999.0.0"));
    }
}
