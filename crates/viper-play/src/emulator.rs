//! Auto-updating downloader and version detector for VIper-managed runtimes
//! (`Darner`, `ReVIctory`, `FoxHound`, and legacy `VIctory-NVIDIA`).
//!
//! All managed runtime executables and release indexes are fetched exclusively from
//! `https://viper-mods.com/releases/<slug>/` (never GitHub, GitLab, or Codeberg) and verified
//! against SHA-256 + byte size when provided by the release pointer/index.

#![cfg_attr(not(windows), allow(dead_code))]

use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::time::Duration;
use std::time::UNIX_EPOCH;

use crate::runtime::{AssetFormat, ManagedRuntime};

/// File name of the legacy VIper-managed VIctory runtime (kept distinct from a user's `victory.exe`).
pub const EXE_NAME: &str = "viper-victory.exe";
const VERSION_FILE: &str = "viper-victory.version";
/// Names used by older VIper builds for the managed runtime (migrated away on update).
const LEGACY_EXE_NAME: &str = "victory.exe";
const LEGACY_VERSION_FILE: &str = "victory.version";
/// Raised to 512 MiB so self-contained runtimes like ReVIctory (~168 MiB) and FoxHound zips fit.
const MAX_EXE_BYTES: u64 = 512 << 20;
const MAX_POINTER_BYTES: u64 = 4096;
const MAX_RELEASES_INDEX_BYTES: u64 = 256 * 1024;
const RELEASES_CACHE_TTL_SECS: u64 = 10 * 60;

/// A release entry published on `https://viper-mods.com/releases/<slug>/releases.json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VictoryRelease {
    pub tag: String,
    #[serde(default)]
    pub published_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct ReleasesCache {
    fetched_at: u64,
    releases: Vec<VictoryRelease>,
}

/// The runtime build `https://viper-mods.com/releases/<slug>/latest.toml` points to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SiteBuild {
    tag: String,
    size: u64,
    sha256: String,
    asset: Option<String>,
}

/// Parses a `latest.toml` pointer (`tag`, `size`, `sha256`, optional `asset`).
fn parse_site_pointer(text: &str) -> Option<SiteBuild> {
    let (mut tag, mut size, mut sha256, mut asset) = (None, None, None, None);
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().trim_matches('"');
        match k.trim() {
            "tag" => tag = Some(v.to_owned()),
            "size" => size = v.parse::<u64>().ok(),
            "sha256" => sha256 = Some(v.to_ascii_lowercase()),
            "asset" if !v.is_empty() && !v.contains('/') && !v.contains('\\') && !v.contains("..") => {
                asset = Some(v.to_owned());
            }
            _ => {}
        }
    }
    let tag = tag?;
    let id = format!("{}{tag}", viper_patch::update::VICTORY_RELEASE_PREFIX);
    viper_patch::update::parse_victory_release_id(&id)?;
    let sha256 = sha256.filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let size = size.filter(|&s| s >= 4096 && s <= MAX_EXE_BYTES)?;
    Some(SiteBuild {
        tag,
        size,
        sha256,
        asset,
    })
}

/// Parses `https://viper-mods.com/releases/<slug>/releases.json`, rejecting unsafe tags/assets.
pub fn parse_site_releases(json: &str) -> Vec<VictoryRelease> {
    let Ok(items) = serde_json::from_str::<Vec<VictoryRelease>>(json) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut item in items {
        let tag = item.tag.trim().to_owned();
        let id = format!("{}{tag}", viper_patch::update::VICTORY_RELEASE_PREFIX);
        if viper_patch::update::parse_victory_release_id(&id).is_none() {
            continue;
        }
        if !seen.insert(tag.clone()) {
            continue;
        }
        item.tag = tag;
        if let Some(ref a) = item.asset {
            if a.is_empty() || a.contains('/') || a.contains('\\') || a.contains("..") {
                item.asset = None;
            }
        }
        if let Some(ref sha) = item.sha256 {
            let lower = sha.to_ascii_lowercase();
            if lower.len() == 64 && lower.bytes().all(|b| b.is_ascii_hexdigit()) {
                item.sha256 = Some(lower);
            } else {
                item.sha256 = None;
            }
        }
        out.push(item);
    }
    out
}

pub fn exe_path(program_dir: &Path) -> PathBuf {
    exe_path_for(program_dir, ManagedRuntime::VictoryNvidia)
}

pub fn exe_path_for(program_dir: &Path, runtime: ManagedRuntime) -> PathBuf {
    runtime.exe_path(program_dir)
}

pub fn installed_version(program_dir: &Path) -> Option<String> {
    installed_version_for(program_dir, ManagedRuntime::VictoryNvidia)
}

/// Returns the version string of a specific managed runtime in `program_dir`, if installed.
pub fn installed_version_for(program_dir: &Path, runtime: ManagedRuntime) -> Option<String> {
    let exe = runtime.exe_path(program_dir);
    let meta = std::fs::metadata(&exe).ok()?;
    if !meta.is_file() {
        return None;
    }
    if let Some(tag) = read_sidecar_version(&runtime.version_file(program_dir), meta.len()) {
        return Some(tag);
    }
    detect_exe_version(&exe)
}

/// Detects a concise version label for a VIctory/Darner executable:
/// 1. Sibling sidecar version tag (for managed runtimes, when recorded byte size matches),
/// 2. PE COFF `TimeDateStamp` formatted as `YYYY-MM-DD` (UTC),
/// 3. File modification date formatted as `YYYY-MM-DD` (UTC).
pub fn detect_exe_version(exe: &Path) -> Option<String> {
    let resolved = crate::victory_patch::resolve_runtime_exe(exe);
    let meta = std::fs::metadata(&resolved).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file_len = meta.len();

    if resolved.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE_NAME)) {
        if let Some(dir) = resolved.parent() {
            if let Some(tag) = read_sidecar_version(&dir.join(VERSION_FILE), file_len) {
                return Some(tag);
            }
        }
    }

    if let Some(ts) = read_pe_timestamp(&resolved) {
        if let Some(date) = format_utc_date(ts) {
            return Some(date);
        }
    }

    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    format_utc_date(mtime)
}

fn read_sidecar_version(path: &Path, expected_exe_len: u64) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let tag = lines.next()?.trim();
    if tag.is_empty() {
        return None;
    }
    if let Some(size_line) = lines.next() {
        let recorded = size_line.trim().parse::<u64>().ok()?;
        if recorded != expected_exe_len {
            return None;
        }
    }
    Some(tag.to_owned())
}

fn write_sidecar_version(path: &Path, tag: &str, exe_len: u64) {
    let content = format!("{tag}\n{exe_len}\n");
    let _ = viper_patch::fetch::write_atomic(path, content.as_bytes());
}

/// Reads the PE32/PE32+ COFF header `TimeDateStamp` from the first 4 KiB of `path`.
fn read_pe_timestamp(path: &Path) -> Option<u64> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 4096];
    let n = file.read(&mut buf).ok()?;
    pe_timestamp_from_bytes(&buf[..n])
}

fn pe_timestamp_from_bytes(buf: &[u8]) -> Option<u64> {
    if buf.len() < 0x40 || &buf[..2] != b"MZ" {
        return None;
    }
    let pe = u32::from_le_bytes(buf.get(0x3c..0x40)?.try_into().ok()?) as usize;
    if buf.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let ts = u32::from_le_bytes(buf.get(pe + 8..pe + 12)?.try_into().ok()?) as u64;
    const MIN_TS: u64 = 1_577_836_800;
    const MAX_TS: u64 = 4_102_444_800;
    (MIN_TS..=MAX_TS).contains(&ts).then_some(ts)
}

/// Formats a UTC Unix timestamp (seconds) as `YYYY-MM-DD`.
fn format_utc_date(secs: u64) -> Option<String> {
    let days = i64::try_from(secs / 86_400).ok()?;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    Some(format!("{year:04}-{m:02}-{d:02}"))
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn load_releases_cache_for(program_dir: &Path, runtime: ManagedRuntime) -> Option<ReleasesCache> {
    let text = std::fs::read_to_string(runtime.releases_cache_file(program_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_releases_cache_for(
    program_dir: &Path,
    runtime: ManagedRuntime,
    releases: &[VictoryRelease],
) {
    let cache = ReleasesCache {
        fetched_at: now_unix_secs(),
        releases: releases.to_vec(),
    };
    if let Ok(bytes) = serde_json::to_vec(&cache) {
        let _ = viper_patch::fetch::write_atomic(&runtime.releases_cache_file(program_dir), &bytes);
    }
}

/// Returns the locally cached list of releases for `runtime` (zero network calls).
pub fn cached_releases_for(program_dir: &Path, runtime: ManagedRuntime) -> Vec<VictoryRelease> {
    load_releases_cache_for(program_dir, runtime)
        .map(|c| c.releases)
        .unwrap_or_default()
}

#[cfg(windows)]
fn fetch_site_latest(runtime: ManagedRuntime) -> Option<SiteBuild> {
    let abort = viper_patch::fetch::Abort::default();
    let url = runtime.spec().latest_pointer_url();
    let bytes =
        viper_patch::fetch::get_within(&url, MAX_POINTER_BYTES, Duration::from_secs(5), &abort)
            .ok()?;
    parse_site_pointer(std::str::from_utf8(&bytes).ok()?)
}

/// Fetches the release list for `runtime` from `https://viper-mods.com/releases/<slug>/releases.json`
/// (falling back to `latest.toml` and then local disk cache).
#[cfg(windows)]
pub fn fetch_releases_for(program_dir: &Path, runtime: ManagedRuntime) -> Vec<VictoryRelease> {
    let spec = runtime.spec();
    let cached = load_releases_cache_for(program_dir, runtime);
    let now = now_unix_secs();
    if let Some(ref c) = cached {
        if !c.releases.is_empty() && now.saturating_sub(c.fetched_at) < RELEASES_CACHE_TTL_SECS {
            return c.releases.clone();
        }
    }

    let abort = viper_patch::fetch::Abort::default();
    if let Ok(bytes) = viper_patch::fetch::get_within(
        &spec.releases_index_url(),
        MAX_RELEASES_INDEX_BYTES,
        Duration::from_secs(6),
        &abort,
    ) {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            let releases = parse_site_releases(text);
            if !releases.is_empty() {
                save_releases_cache_for(program_dir, runtime, &releases);
                return releases;
            }
        }
    }

    if let Some(latest) = fetch_site_latest(runtime) {
        let list = vec![VictoryRelease {
            tag: latest.tag,
            published_at: String::new(),
            size: Some(latest.size),
            sha256: Some(latest.sha256),
            asset: latest.asset,
        }];
        save_releases_cache_for(program_dir, runtime, &list);
        return list;
    }

    cached.map(|c| c.releases).unwrap_or_default()
}

/// Removes a `victory.exe` that an older VIper build downloaded beside `viper.exe`.
#[cfg(windows)]
fn migrate_legacy(program_dir: &Path) {
    let legacy = program_dir.join(LEGACY_EXE_NAME);
    let sidecar = program_dir.join(LEGACY_VERSION_FILE);
    let Ok(meta) = std::fs::metadata(&legacy) else {
        return;
    };
    if read_sidecar_version(&sidecar, meta.len()).is_none() {
        return;
    }
    let referenced = viper_patch::update::saved_runtimes(program_dir)
        .iter()
        .any(|r| match &r.kind {
            viper_patch::update::RuntimeKind::Victory { path } => {
                Path::new(path)
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(LEGACY_EXE_NAME))
                    && Path::new(path)
                        .parent()
                        .is_some_and(|p| same_dir(p, program_dir))
            }
            _ => false,
        });
    if referenced {
        return;
    }
    if std::fs::remove_file(&legacy).is_ok() {
        let _ = std::fs::remove_file(&sidecar);
        println!("removed legacy VIper-managed {}", legacy.display());
    }
}

#[cfg(windows)]
fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Ensures the managed `runtime` in `program_dir` is installed at `pinned_tag` (or latest from
/// `https://viper-mods.com/releases/<slug>/`).
#[cfg(windows)]
pub fn ensure_version_for(
    program_dir: &Path,
    runtime: ManagedRuntime,
    pinned_tag: Option<&str>,
    status: &dyn Fn(&str),
) -> Result<PathBuf, String> {
    if runtime == ManagedRuntime::VictoryNvidia {
        migrate_legacy(program_dir);
    }

    let spec = runtime.spec();
    let dest = runtime.exe_path(program_dir);
    let version_file = runtime.version_file(program_dir);
    let installed_tag = std::fs::metadata(&dest)
        .ok()
        .and_then(|m| read_sidecar_version(&version_file, m.len()));

    let custom_url = if pinned_tag.is_none() {
        std::env::var("VIPER_EMULATOR_URL")
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    } else {
        None
    };

    let (target_tag, download_url, check): (Option<String>, String, Option<(u64, String)>) =
        if let Some(url) = custom_url {
            if dest.is_file() {
                return Ok(dest);
            }
            (None, url, None)
        } else if let Some(tag) = pinned_tag {
            if dest.is_file() && installed_tag.as_deref() == Some(tag) {
                return Ok(dest);
            }
            let releases = fetch_releases_for(program_dir, runtime);
            let matched = releases.iter().find(|r| r.tag == tag);
            let asset = matched
                .and_then(|r| r.asset.as_deref())
                .unwrap_or_else(|| spec.asset.default_asset_name());
            let check = matched.and_then(|r| Some((r.size?, r.sha256.clone()?)));
            (Some(tag.to_owned()), spec.asset_download_url(tag, asset), check)
        } else {
            status(&format!("Checking for {} updates...", spec.display_name));
            match fetch_site_latest(runtime) {
                Some(latest) => {
                    if dest.is_file() && installed_tag.as_deref() == Some(latest.tag.as_str()) {
                        return Ok(dest);
                    }
                    let asset = latest
                        .asset
                        .as_deref()
                        .unwrap_or_else(|| spec.asset.default_asset_name());
                    let url = spec.asset_download_url(&latest.tag, asset);
                    (Some(latest.tag), url, Some((latest.size, latest.sha256)))
                }
                None => {
                    if dest.is_file() {
                        println!(
                            "could not check for {} updates; using installed {}",
                            spec.display_name,
                            dest.display()
                        );
                        return Ok(dest);
                    }
                    return Err(format!(
                        "could not reach viper-mods.com for {}",
                        spec.display_name
                    ));
                }
            }
        };

    match &target_tag {
        Some(tag) => status(&format!("Downloading {} {tag}...", spec.display_name)),
        None => status(&format!("Downloading {}...", spec.display_name)),
    }
    println!("downloading {} from {download_url}", spec.display_name);
    let download_result = match &check {
        Some((size, sha256)) => viper_patch::fetch::get_checked(&download_url, *size, sha256),
        None => viper_patch::fetch::get(&download_url, MAX_EXE_BYTES),
    };
    let bytes = match download_result {
        Ok(b) => b,
        Err(e) => {
            if dest.is_file() {
                println!(
                    "{} download failed ({e}); using installed copy",
                    spec.display_name
                );
                return Ok(dest);
            }
            return Err(format!("could not download {}: {e}", spec.display_name));
        }
    };

    match spec.asset {
        AssetFormat::SingleExe { .. } => {
            if bytes.len() < 4096 || &bytes[..2] != b"MZ" {
                return Err(format!(
                    "{download_url}: downloaded file is not a valid Windows executable"
                ));
            }
            if let Err(e) = viper_patch::fetch::write_atomic(&dest, &bytes) {
                if dest.is_file() {
                    println!(
                        "could not replace {}: {e}; using installed copy",
                        dest.display()
                    );
                    return Ok(dest);
                }
                return Err(e);
            }
            match &target_tag {
                Some(tag) => write_sidecar_version(&version_file, tag, bytes.len() as u64),
                None => {
                    let _ = std::fs::remove_file(&version_file);
                }
            }
            Ok(dest)
        }
        AssetFormat::ZipArchive {
            install_dir,
            preserve_files,
            ..
        } => {
            let dir = program_dir.join(install_dir);
            extract_runtime_zip(&bytes, &dir, preserve_files)?;
            let exe_len = std::fs::metadata(&dest)
                .map_err(|_| {
                    format!(
                        "{} archive did not contain {}",
                        spec.display_name,
                        dest.display()
                    )
                })?
                .len();
            match &target_tag {
                Some(tag) => write_sidecar_version(&version_file, tag, exe_len),
                None => {
                    let _ = std::fs::remove_file(&version_file);
                }
            }
            Ok(dest)
        }
    }
}

/// Extracts a runtime `.zip` archive into `dest_dir`, skipping any user-preserved files that
/// already exist on disk (such as FoxHound's `profile.toml` and table `.bin` files).
#[cfg(windows)]
fn extract_runtime_zip(
    bytes: &[u8],
    dest_dir: &Path,
    preserve_files: &[&str],
) -> Result<(), String> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)
        .map_err(|e| format!("invalid runtime zip archive: {e}"))?;
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("cannot create {}: {e}", dest_dir.display()))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("cannot read zip entry {i}: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(PathBuf::from) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let out_path = dest_dir.join(&rel);
        let file_name = out_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if out_path.is_file()
            && preserve_files
                .iter()
                .any(|p| p.eq_ignore_ascii_case(file_name))
        {
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("cannot extract {}: {e}", rel.display()))?;
        viper_patch::fetch::write_atomic(&out_path, &data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_site_pointer() {
        let sha = "8997fdb3da56bde89e185d268859de2f59ba8b1c314ff3dc9c740ed719efa6d1";
        let text = format!(
            "# comment\ntag = \"v2026.12.01.02\"\nsize = 19876864\nsha256 = \"{}\"\nasset = \"darner.exe\"\n",
            sha.to_uppercase()
        );
        assert_eq!(
            parse_site_pointer(&text),
            Some(SiteBuild {
                tag: "v2026.12.01.02".into(),
                size: 19_876_864,
                sha256: sha.into(),
                asset: Some("darner.exe".into()),
            })
        );
        assert_eq!(parse_site_pointer(&text.replace("v2026.12.01.02", "../x")), None);
        assert_eq!(parse_site_pointer(&text.replace(&sha.to_uppercase(), "abc")), None);
        assert_eq!(parse_site_pointer("<html>not found</html>"), None);
    }

    #[test]
    fn parses_site_releases_and_rejects_unsafe_tags() {
        let sample = r#"[
            {"tag":"v2026.12.01.02","publishedAt":"2026-12-03","size":19876864,"sha256":"8997fdb3da56bde89e185d268859de2f59ba8b1c314ff3dc9c740ed719efa6d1","asset":"darner.exe"},
            {"tag":"../evil","publishedAt":"2026-12-03","asset":"darner.exe"}
        ]"#;
        let parsed = parse_site_releases(sample);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].tag, "v2026.12.01.02");
        assert_eq!(parsed[0].asset.as_deref(), Some("darner.exe"));
    }

    #[test]
    fn round_trips_releases_cache() {
        let dir = std::env::temp_dir().join(format!("viper-emu-relcache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        assert!(cached_releases_for(&dir, ManagedRuntime::Darner).is_empty());
        let list = vec![VictoryRelease {
            tag: "v2026.12.01.02".into(),
            published_at: "2026-12-03".into(),
            size: Some(19_876_864),
            sha256: None,
            asset: Some("darner.exe".into()),
        }];
        save_releases_cache_for(&dir, ManagedRuntime::Darner, &list);
        assert_eq!(cached_releases_for(&dir, ManagedRuntime::Darner), list);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_utc_dates() {
        assert_eq!(format_utc_date(1_795_876_066).as_deref(), Some("2026-11-28"));
        assert_eq!(format_utc_date(1_577_836_800).as_deref(), Some("2020-01-01"));
    }

    #[test]
    fn reads_pe_timestamp_and_sidecar_version() {
        let dir = std::env::temp_dir().join(format!("viper-emu-ver-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let exe = ManagedRuntime::Darner.exe_path(&dir);
        let mut pe = vec![0u8; 256];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        pe[0x88..0x8c].copy_from_slice(&1_795_876_066u32.to_le_bytes());
        std::fs::write(&exe, &pe).unwrap();

        assert_eq!(
            installed_version_for(&dir, ManagedRuntime::Darner).as_deref(),
            Some("2026-11-28")
        );
        write_sidecar_version(
            &ManagedRuntime::Darner.version_file(&dir),
            "v2026.12.01.02",
            pe.len() as u64,
        );
        assert_eq!(
            installed_version_for(&dir, ManagedRuntime::Darner).as_deref(),
            Some("v2026.12.01.02")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
