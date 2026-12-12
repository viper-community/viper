//! Install funnel: when VIper was installed from the zip (install.bat wrote
//! `%LOCALAPPDATA%\VIper\install.toml`), the launcher reports how far that install got
//! (`launcher_start`, `game_start`, `launcher_fatal`, `game_crash`) to viper-mods.com, so the
//! zip download can be compared with how many installs reach the game. A launcher without
//! install.toml sends nothing.
//!
//! Each stage is sent at most once per launcher run, on a background thread, through curl with a
//! short timeout; nothing here ever blocks the window or the game.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const EVENT_URL: &str = "https://viper-mods.com/api/install/event";
const MAX_DETAIL: usize = 200;
const MAX_RUNTIME: usize = 40;
const MAX_VERSION: usize = 40;

/// What install.bat recorded about this install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallInfo {
    /// 32 lowercase hex digits.
    pub install_id: String,
    /// `zip-v1` for the first zip installer.
    pub source: String,
}

/// Reads `install_id` and `source` from install.toml's text. `None` when the id is missing or is
/// not 32 hex digits (then nothing is ever sent).
pub fn parse_install_toml(text: &str) -> Option<InstallInfo> {
    let mut id = None;
    let mut source = None;
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        let Some((key, value)) = line.split_once('=') else { continue };
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.split_once('"').map(|(inner, _)| inner))
            .unwrap_or_else(|| value.split('#').next().unwrap_or("").trim());
        match key.trim() {
            "install_id" => id = Some(value.to_ascii_lowercase()),
            "source" => source = Some(value.to_string()),
            _ => {}
        }
    }
    let id = id?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let source = source.filter(|s| !s.is_empty()).unwrap_or_else(|| "zip-v1".into());
    Some(InstallInfo { install_id: id, source: clip(&source, MAX_RUNTIME) })
}

/// `s` cut to at most `max` bytes on a character boundary, without control characters.
fn clip(s: &str, max: usize) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim();
    if clean.len() <= max {
        return clean.to_string();
    }
    let mut end = max;
    while !clean.is_char_boundary(end) {
        end -= 1;
    }
    clean[..end].to_string()
}

/// The JSON body for one event (contract v1).
pub fn payload(info: &InstallInfo, stage: &str, version: &str, runtime: &str, detail: &str) -> String {
    serde_json::json!({
        "v": 1,
        "install_id": info.install_id,
        "source": info.source,
        "stage": stage,
        "version": clip(version, MAX_VERSION),
        "runtime": clip(runtime, MAX_RUNTIME),
        "detail": clip(&crate::beta_logs::redact_log(detail), MAX_DETAIL),
    })
    .to_string()
}

/// `%LOCALAPPDATA%\VIper\install.toml`.
fn install_toml_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&base).join("VIper").join("install.toml"))
}

fn info() -> Option<&'static InstallInfo> {
    static INFO: OnceLock<Option<InstallInfo>> = OnceLock::new();
    INFO.get_or_init(|| {
        let text = std::fs::read_to_string(install_toml_path()?).ok()?;
        parse_install_toml(&text)
    })
    .as_ref()
}

static PENDING: AtomicUsize = AtomicUsize::new(0);

/// Sends `stage` once per launcher run (later calls for the same stage do nothing), in the
/// background. Does nothing when this install did not come from the zip.
pub fn send(stage: &'static str, runtime: &str, detail: &str) {
    let Some(info) = info() else { return };
    static SENT: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    {
        let Ok(mut sent) = SENT.lock() else { return };
        if !sent.get_or_insert_with(HashSet::new).insert(stage) {
            return;
        }
    }
    let body = payload(info, stage, env!("CARGO_PKG_VERSION"), runtime, detail);
    PENDING.fetch_add(1, Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("install-funnel".into()).spawn(move || {
        // One try and at most one retry: the contract allows two, and none of this may linger.
        for attempt in 0..2 {
            if post(&body) {
                break;
            }
            if attempt == 0 {
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        PENDING.fetch_sub(1, Ordering::SeqCst);
    });
    if spawned.is_err() {
        PENDING.fetch_sub(1, Ordering::SeqCst);
    }
    println!("install funnel {stage}");
}

/// Waits at most `max` for events still being sent (before the launcher exits, so a
/// `launcher_fatal` or `game_crash` isn't cut off). Returns at once when none are pending.
pub fn flush(max: Duration) {
    let start = Instant::now();
    while PENDING.load(Ordering::SeqCst) > 0 && start.elapsed() < max {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One POST through curl (part of Windows 10 1803 and later). `true` on a 2xx answer.
fn post(body: &str) -> bool {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsS",
        "--max-time",
        "5",
        "-o",
        if cfg!(windows) { "NUL" } else { "/dev/null" },
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "--data-binary",
        "@-",
        EVENT_URL,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else { return false };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.as_bytes());
    }
    child.wait().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn parses_install_toml_from_install_bat() {
        let text = format!(
            "\u{feff}# written by install.bat\r\ninstall_id = \"{}\"\r\nsource = \"zip-v1\"\r\ninstalled = \"2026-12-12T03:00:00Z\"\r\nzip_version = \"0.2.26-beta.8\"\r\n",
            ID.to_ascii_uppercase()
        );
        let info = parse_install_toml(&text).unwrap();
        assert_eq!(info.install_id, ID);
        assert_eq!(info.source, "zip-v1");
    }

    #[test]
    fn rejects_missing_or_malformed_ids() {
        assert_eq!(parse_install_toml("source = \"zip-v1\"\n"), None);
        assert_eq!(parse_install_toml("install_id = \"1234\"\n"), None);
        assert_eq!(parse_install_toml(&format!("install_id = \"{}zz\"\n", &ID[..30])), None);
        assert_eq!(parse_install_toml(""), None);
    }

    #[test]
    fn source_defaults_to_zip_v1() {
        let info = parse_install_toml(&format!("install_id = {ID} # bare\n")).unwrap();
        assert_eq!(info.install_id, ID);
        assert_eq!(info.source, "zip-v1");
    }

    #[test]
    fn payload_follows_the_contract() {
        let info = InstallInfo { install_id: ID.into(), source: "zip-v1".into() };
        let body = payload(&info, "game_start", "0.2.26-beta.8", "VIctory", "");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["install_id"], ID);
        assert_eq!(v["source"], "zip-v1");
        assert_eq!(v["stage"], "game_start");
        assert_eq!(v["version"], "0.2.26-beta.8");
        assert_eq!(v["runtime"], "VIctory");
        assert_eq!(v["detail"], "");
        assert_eq!(v.as_object().unwrap().len(), 7);
    }

    #[test]
    fn payload_clips_and_redacts() {
        let info = InstallInfo { install_id: ID.into(), source: "zip-v1".into() };
        let users = concat!("Use", "rs");
        let detail = format!("cannot open C:\\{users}\\Alice\\game.exe\n{}", "é".repeat(300));
        let body = payload(&info, "launcher_fatal", &"9".repeat(60), &"r".repeat(60), &detail);
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        let d = v["detail"].as_str().unwrap();
        assert!(d.len() <= MAX_DETAIL);
        assert!(!d.contains("Alice"));
        assert!(!d.contains('\n'));
        assert_eq!(v["version"].as_str().unwrap().len(), MAX_VERSION);
        assert_eq!(v["runtime"].as_str().unwrap().len(), MAX_RUNTIME);
    }
}
