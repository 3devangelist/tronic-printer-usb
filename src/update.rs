//! Looks for a newer release on GitHub, once, in the background. It only tells the user: the
//! banner opens the release page, where the installer (`setup.exe`) is the download.
//!
//! The repository comes from `TRONIC_REPO` ("owner/name"), which the workflows set at build time to
//! the repository they run in. A local build leaves it unset and never goes online.
//!
//! This is a fork that prints over USB. The original app prints over Bluetooth, so one of its
//! releases is never an update for this one: [`source`] refuses its repository, and [`parse`] only
//! takes a page of the repository that was asked. No release there yet means no message.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use rune::Waker;

/// A release newer than the running app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    /// The release page on github.com.
    pub url: String,
}

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Who publishes the original (Bluetooth) app this one was forked from.
const UPSTREAM_OWNER: &str = "atostivint";

/// The repository to ask, from what the build was given: "owner/name", and never the original's.
fn source(repo: Option<&str>) -> Option<&str> {
    let repo = repo?.trim();
    let (owner, name) = repo.split_once('/')?;
    let usable = !owner.is_empty() && !name.is_empty() && !name.contains('/');
    (usable && !owner.eq_ignore_ascii_case(UPSTREAM_OWNER)).then_some(repo)
}

/// Start the check on its own thread. The receiver gets one message, and only if there is an update.
pub fn spawn(waker: Waker) -> Receiver<Update> {
    let (tx, rx) = channel();
    if let Some(repo) = source(option_env!("TRONIC_REPO")) {
        let _ = std::thread::Builder::new().name("update-check".into()).spawn(move || {
            if let Some(update) = latest(repo) {
                if tx.send(update).is_ok() {
                    waker();
                }
            }
        });
    }
    rx
}

fn latest(repo: &str) -> Option<Update> {
    let body = ureq::get(&format!("https://api.github.com/repos/{repo}/releases/latest"))
        .set("User-Agent", concat!("tronic-printer-usb/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .call()
        .ok()?
        .into_string()
        .ok()?;
    parse(&body, repo, CURRENT)
}

/// The update described by a GitHub "latest release" reply of `repo`, if it is newer than `current`.
fn parse(body: &str, repo: &str, current: &str) -> Option<Update> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    if json["draft"].as_bool() == Some(true) || json["prerelease"].as_bool() == Some(true) {
        return None;
    }
    let tag = json["tag_name"].as_str()?;
    let url = json["html_url"].as_str()?;
    // Only ever open a github.com page of that same repository. GitHub keeps the capitals the
    // owner chose, whatever was asked, so they do not count.
    let page = format!("https://github.com/{repo}/").to_ascii_lowercase();
    if !url.to_ascii_lowercase().starts_with(&page) || !newer(tag, current) {
        return None;
    }
    Some(Update { version: tag.trim_start_matches('v').to_string(), url: url.to_string() })
}

fn numbers(v: &str) -> Option<Vec<u64>> {
    v.trim().trim_start_matches('v').split('.').map(|p| p.split(['-', '+']).next()?.parse().ok()).collect()
}

/// Is version `a` ("v1.2.3" or "1.2.3") newer than `b`?
fn newer(a: &str, b: &str) -> bool {
    match (numbers(a), numbers(b)) {
        (Some(mut x), Some(mut y)) => {
            let n = x.len().max(y.len());
            x.resize(n, 0);
            y.resize(n, 0);
            x > y
        }
        _ => false,
    }
}

/// Open a page in the default browser.
pub fn open(url: &str) {
    if url.starts_with("https://github.com/") {
        let _ = opener_command(url).spawn();
    }
}

/// Show a folder in the system's file manager (Explorer, Finder, or what handles it on Linux).
pub fn open_folder(dir: &std::path::Path) -> std::io::Result<std::process::Child> {
    opener_command(dir.as_os_str()).spawn()
}

/// The command that hands a URL or a folder to the desktop: `rundll32` (URLs) or `explorer`
/// (folders) on Windows, `open` on macOS, `xdg-open` elsewhere.
fn opener_command(target: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let target = target.as_ref();
    let is_url = target.to_str().is_some_and(|t| t.starts_with("https://"));
    let mut cmd;
    if cfg!(windows) {
        if is_url {
            cmd = std::process::Command::new("rundll32");
            cmd.arg("url.dll,FileProtocolHandler");
        } else {
            cmd = std::process::Command::new("explorer");
        }
    } else if cfg!(target_os = "macos") {
        cmd = std::process::Command::new("open");
    } else {
        cmd = std::process::Command::new("xdg-open");
    }
    cmd.arg(target);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opener_is_the_systems_own() {
        let cmd = opener_command("https://github.com/o/r");
        let program = cmd.get_program().to_string_lossy().into_owned();
        let expected = if cfg!(windows) { "rundll32" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        assert_eq!(program, expected);
        let last = cmd.get_args().last().unwrap().to_string_lossy().into_owned();
        assert_eq!(last, "https://github.com/o/r");
    }

    #[test]
    fn compares_versions() {
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(!newer("nightly", "0.1.0"));
    }

    #[test]
    fn never_asks_the_original_repository() {
        assert_eq!(source(Some("o/r")), Some("o/r"));
        assert_eq!(source(Some("atostivint/tronic-printer-app")), None);
        assert_eq!(source(Some("Atostivint/anything")), None);
        for wrong in ["", "o", "o/", "/r", "o/r/x"] {
            assert_eq!(source(Some(wrong)), None, "{wrong:?}");
        }
        assert_eq!(source(None), None);
    }

    #[test]
    fn reads_a_release() {
        let reply = r#"{"tag_name":"v0.2.0","html_url":"https://github.com/o/r/releases/tag/v0.2.0","draft":false,"prerelease":false}"#;
        let u = parse(reply, "o/r", "0.1.0").unwrap();
        assert_eq!((u.version.as_str(), u.url.as_str()), ("0.2.0", "https://github.com/o/r/releases/tag/v0.2.0"));
        assert!(parse(reply, "O/R", "0.1.0").is_some(), "capitals do not matter");
        assert!(parse(reply, "o/r", "0.2.0").is_none());
        assert!(parse(reply, "o/other", "0.1.0").is_none(), "a page of another repository");
        assert!(parse(&reply.replace("https://github.com", "https://evil.example"), "o/r", "0.1.0").is_none());
        assert!(parse(&reply.replace("\"prerelease\":false", "\"prerelease\":true"), "o/r", "0.1.0").is_none());
        // What GitHub answers while there is no release (it comes with a 404).
        assert!(parse(r#"{"message":"Not Found"}"#, "o/r", "0.1.0").is_none());
    }
}
