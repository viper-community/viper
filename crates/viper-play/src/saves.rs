//! Unified save folder discovery, auto-seeding, and safe backup-before-import across runtimes.
//!
//! By default VIper unifies saves across Darner, LARP, LARP (AMD), VIctory-NVIDIA, ReVIctory,
//! FoxHound, and custom runtimes into `%LOCALAPPDATA%\victory\data` (via `VICTORY_DATA_DIR`,
//! `DARNER_DATA_DIR`, and `LARP_DATA_DIR`), so switching runtimes never hides a player's saves.

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use viper_patch::update::{RuntimeEntry, RuntimeKind};

use crate::runtime::{ManagedRuntime, RuntimeSelection};

/// A detected save directory on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedSaveSource {
    pub label: String,
    pub path: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub modified_epoch: u64,
    pub is_active: bool,
}

/// Result of importing saves from one folder into another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub files_copied: usize,
    pub backup_path: Option<PathBuf>,
}

fn local_app_data() -> Option<PathBuf> {
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(local));
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(home).join(".local").join("share"));
        }
    }
    None
}

/// The unified save directory shared across all runtimes (`%LOCALAPPDATA%\VIper\data` on Windows,
/// or `$HOME/.local/share/VIper/data` on non-Windows).
pub fn shared_saves_dir() -> Option<PathBuf> {
    shared_saves_dir_in(local_app_data().as_deref())
}

fn shared_saves_dir_in(local_app: Option<&Path>) -> Option<PathBuf> {
    local_app.map(|base| base.join("VIper").join("data"))
}

fn backups_root_in(local_app: Option<&Path>) -> PathBuf {
    local_app
        .map(|base| base.join("VIper").join("save-backups"))
        .unwrap_or_else(|| std::env::temp_dir().join("VIper").join("save-backups"))
}

/// Extracts the executable path from a saved `RuntimeEntry`.
fn runtime_entry_exe(entry: &RuntimeEntry) -> Option<PathBuf> {
    match &entry.kind {
        RuntimeKind::Victory { path } => {
            let p = path.trim();
            (!p.is_empty()).then(|| PathBuf::from(p))
        }
        RuntimeKind::Custom { command } => {
            let trimmed = command.trim();
            let token = if let Some(rest) = trimmed.strip_prefix('"') {
                rest.split('"').next().unwrap_or("")
            } else {
                trimmed.split_whitespace().next().unwrap_or("")
            };
            (!token.is_empty()).then(|| PathBuf::from(token))
        }
    }
}

/// Matches `main.rs`: LARP's `bin/launch.ps1` stores `data/` under the parent of `bin/`.
fn larp_root_from_exe(exe: &Path) -> PathBuf {
    let rt_dir = exe.parent().unwrap_or(exe);
    rt_dir.parent().unwrap_or(rt_dir).to_path_buf()
}

fn is_larp_exe(exe: &Path) -> bool {
    exe.file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("larp"))
}

fn is_darner_exe(exe: &Path) -> bool {
    exe.file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("darner"))
}

/// Returns the active save directory given the current `share_saves` toggle and selected runtime.
pub fn active_saves_dir(
    share_saves: bool,
    selected_runtime: Option<&str>,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Option<PathBuf> {
    active_saves_dir_in(
        local_app_data().as_deref(),
        share_saves,
        selected_runtime,
        saved_runtimes,
        game_dir,
        program_dir,
    )
}

fn active_saves_dir_in(
    local_app: Option<&Path>,
    share_saves: bool,
    selected_runtime: Option<&str>,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Option<PathBuf> {
    if share_saves {
        return shared_saves_dir_in(local_app);
    }

    match RuntimeSelection::parse(selected_runtime) {
        RuntimeSelection::Managed { runtime, .. } => match runtime {
            ManagedRuntime::Darner => local_app.map(|b| b.join("darner").join("data")),
            ManagedRuntime::Larp | ManagedRuntime::LarpAmd => {
                let exe = runtime.exe_path(program_dir);
                let prog_data = larp_root_from_exe(&exe).join("data");
                if !prog_data.is_dir() {
                    if let Some(gd) = game_dir {
                        let sub = if runtime == ManagedRuntime::LarpAmd {
                            "larp-amd"
                        } else {
                            "larp"
                        };
                        let gd_direct = gd.join("runtimes").join(sub).join("data");
                        if gd_direct.is_dir() {
                            return Some(gd_direct);
                        }
                    }
                }
                Some(prog_data)
            }
            ManagedRuntime::VictoryNvidia
            | ManagedRuntime::ReVictory
            | ManagedRuntime::FoxHound
            | ManagedRuntime::VictoryXmem => local_app.map(|b| b.join("victory").join("data")),
        },
        RuntimeSelection::Saved(id) => {
            if let Some(entry) = saved_runtimes.iter().find(|r| r.id == id) {
                if let Some(exe) = runtime_entry_exe(entry) {
                    if is_larp_exe(&exe) {
                        return Some(larp_root_from_exe(&exe).join("data"));
                    }
                    if is_darner_exe(&exe) {
                        return local_app.map(|b| b.join("darner").join("data"));
                    }
                }
            }
            local_app.map(|b| b.join("victory").join("data"))
        }
        RuntimeSelection::Auto => local_app.map(|b| b.join("victory").join("data")),
    }
}

/// Recursively counts files, sums bytes, and finds the newest modification timestamp in `dir`.
fn dir_stats(dir: &Path) -> (usize, u64, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut newest = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                files += 1;
                bytes = bytes.saturating_add(meta.len());
                if let Ok(m) = meta.modified() {
                    if let Ok(dur) = m.duration_since(UNIX_EPOCH) {
                        newest = newest.max(dur.as_secs());
                    }
                }
            }
        }
    }
    (files, bytes, newest)
}

fn canonical_key(path: &Path) -> PathBuf {
    let p = std::fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        PathBuf::from(p.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        p
    }
}

fn push_larp_sub_candidates(
    out: &mut Vec<(String, PathBuf)>,
    base: &Path,
    subdir: &str,
    label_prefix: &str,
) {
    let root = base.join("runtimes").join(subdir);
    if !root.is_dir() {
        return;
    }
    let direct = root.join("data");
    if direct.is_dir() {
        out.push((label_prefix.to_string(), direct));
    }
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let data = p.join("data");
                if data.is_dir() {
                    let sub_name = entry.file_name().to_string_lossy().into_owned();
                    out.push((format!("{label_prefix} ({sub_name})"), data));
                }
            }
        }
    }
}

/// Scans known VIctory, Darner, LARP, and saved custom runtime save locations.
///
/// Deduplicates canonicalized paths and includes any existing directory with at least one file
/// (empty directories are omitted unless they are the currently active save folder).
pub fn scan_save_sources(
    active: Option<&Path>,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Vec<DetectedSaveSource> {
    scan_save_sources_in(
        local_app_data().as_deref(),
        active,
        saved_runtimes,
        game_dir,
        program_dir,
    )
}

fn scan_save_sources_in(
    local_app: Option<&Path>,
    active: Option<&Path>,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Vec<DetectedSaveSource> {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();

    if let Some(local) = local_app {
        candidates.push(("VIper Shared".into(), local.join("VIper").join("data")));
        candidates.push(("VIctory".into(), local.join("victory").join("data")));
        candidates.push(("Darner".into(), local.join("darner").join("data")));
        candidates.push(("LARP (LocalAppData)".into(), local.join("larp").join("data")));
    }

    if let Some(gd) = game_dir {
        push_larp_sub_candidates(&mut candidates, gd, "larp", "LARP");
        push_larp_sub_candidates(&mut candidates, gd, "larp-amd", "LARP AMD");
    }

    push_larp_sub_candidates(&mut candidates, program_dir, "larp", "LARP");
    push_larp_sub_candidates(&mut candidates, program_dir, "larp-amd", "LARP AMD");

    for entry in saved_runtimes {
        if let Some(exe) = runtime_entry_exe(entry) {
            if is_larp_exe(&exe) {
                let data = larp_root_from_exe(&exe).join("data");
                candidates.push((format!("{} (LARP)", entry.name), data));
            }
        }
    }

    let active_key = active.map(canonical_key);
    if let Some(act) = active {
        candidates.push(("Active Save Folder".into(), act.to_path_buf()));
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut results: Vec<DetectedSaveSource> = Vec::new();

    for (label, path) in candidates {
        if !path.is_dir() {
            continue;
        }
        let key = canonical_key(&path);
        if !seen.insert(key.clone()) {
            continue;
        }
        let is_active = active_key.as_ref().is_some_and(|ak| ak == &key);
        let (file_count, total_bytes, modified_epoch) = dir_stats(&path);
        if file_count == 0 && !is_active {
            continue;
        }
        results.push(DetectedSaveSource {
            label,
            path: path.display().to_string(),
            file_count,
            total_bytes,
            modified_epoch,
            is_active,
        });
    }

    results.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then_with(|| b.modified_epoch.cmp(&a.modified_epoch))
            .then_with(|| a.label.cmp(&b.label))
    });
    results
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dst)
        .map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
    let mut copied = 0usize;
    let entries = std::fs::read_dir(src)
        .map_err(|e| format!("cannot read {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot read entry in {}: {e}", src.display()))?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let meta = entry
            .metadata()
            .map_err(|e| format!("cannot stat {}: {e}", src_path.display()))?;
        if meta.is_dir() {
            copied += copy_dir_recursive(&src_path, &dst_path)?;
        } else if meta.is_file() {
            std::fs::copy(&src_path, &dst_path).map_err(|e| {
                format!(
                    "cannot copy {} -> {}: {e}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
            copied += 1;
        }
    }
    Ok(copied)
}

/// Safely imports saves from `src_dir` into `dst_dir`.
///
/// Rejects if `src_dir` and `dst_dir` resolve to the same folder or if `src_dir` has no files.
/// If `dst_dir` already contains files, creates a timestamped backup under
/// `%LOCALAPPDATA%\VIper\save-backups\<unix_ts>\` before copying `src_dir` into `dst_dir`.
pub fn import_saves_from(src_dir: &Path, dst_dir: &Path) -> Result<ImportSummary, String> {
    import_saves_from_with_backups(src_dir, dst_dir, &backups_root_in(local_app_data().as_deref()))
}

fn import_saves_from_with_backups(
    src_dir: &Path,
    dst_dir: &Path,
    backups_root: &Path,
) -> Result<ImportSummary, String> {
    if !src_dir.is_dir() {
        return Err(format!("Source folder does not exist: {}", src_dir.display()));
    }
    let src_key = canonical_key(src_dir);
    let dst_key = canonical_key(dst_dir);
    if src_key == dst_key {
        return Err("Source and destination save folders are the same.".into());
    }
    if dst_key.starts_with(&src_key) || src_key.starts_with(&dst_key) {
        return Err("Source and destination save folders cannot be nested inside each other.".into());
    }

    let (src_files, _, _) = dir_stats(src_dir);
    if src_files == 0 {
        return Err(format!("Source folder contains no save files: {}", src_dir.display()));
    }

    let backup_path = if dst_dir.is_dir() && dir_stats(dst_dir).0 > 0 {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut candidate = backups_root.join(ts.to_string());
        let mut suffix = 1u32;
        while candidate.exists() {
            candidate = backups_root.join(format!("{ts}-{suffix}"));
            suffix += 1;
        }
        copy_dir_recursive(dst_dir, &candidate)?;
        Some(candidate)
    } else {
        None
    };

    let files_copied = copy_dir_recursive(src_dir, dst_dir)?;
    Ok(ImportSummary {
        files_copied,
        backup_path,
    })
}

/// On launch when `share_saves` is enabled, checks all known runtime save locations:
/// - If `shared_dir` is missing or empty, copies the newest non-empty save folder into `shared_dir`.
/// - If `shared_dir` already has files, and another runtime folder has a strictly newer save
///   (`modified_epoch > shared_newest + 2s`), automatically backs up `shared_dir` to
///   `%LOCALAPPDATA%\VIper\save-backups\<unix_ts>\` and copies the newer save into `shared_dir`.
pub fn maybe_auto_seed_shared_saves(
    shared_dir: &Path,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Option<usize> {
    maybe_auto_seed_shared_saves_in(
        local_app_data().as_deref(),
        shared_dir,
        saved_runtimes,
        game_dir,
        program_dir,
    )
}

fn maybe_auto_seed_shared_saves_in(
    local_app: Option<&Path>,
    shared_dir: &Path,
    saved_runtimes: &[RuntimeEntry],
    game_dir: Option<&Path>,
    program_dir: &Path,
) -> Option<usize> {
    let (dst_files, _, dst_newest) = if shared_dir.is_dir() {
        dir_stats(shared_dir)
    } else {
        (0, 0, 0)
    };
    let shared_key = canonical_key(shared_dir);
    let mut sources: Vec<DetectedSaveSource> = scan_save_sources_in(
        local_app,
        Some(shared_dir),
        saved_runtimes,
        game_dir,
        program_dir,
    )
    .into_iter()
    .filter(|s| s.file_count > 0 && canonical_key(Path::new(&s.path)) != shared_key)
    .collect();

    if sources.is_empty() {
        return None;
    }

    sources.sort_by(|a, b| {
        b.modified_epoch
            .cmp(&a.modified_epoch)
            .then_with(|| b.file_count.cmp(&a.file_count))
    });
    let best = &sources[0];
    // If the shared folder already has files, only sync when another runtime folder has a
    // strictly newer save (>2s tolerance for filesystem mtime granularity).
    if dst_files > 0 && best.modified_epoch <= dst_newest.saturating_add(2) {
        return None;
    }
    let src_path = Path::new(&best.path);
    let backups_root = backups_root_in(local_app);
    match import_saves_from_with_backups(src_path, shared_dir, &backups_root) {
        Ok(summary) if summary.files_copied > 0 => {
            if let Some(ref backup) = summary.backup_path {
                println!(
                    "saves          synced newer save ({} file(s)) from {} ({}) -> {} (backup: {})",
                    summary.files_copied,
                    best.label,
                    best.path,
                    shared_dir.display(),
                    backup.display()
                );
            } else {
                println!(
                    "saves          auto-seeded {} file(s) from {} ({}) -> {}",
                    summary.files_copied,
                    best.label,
                    best.path,
                    shared_dir.display()
                );
            }
            Some(summary.files_copied)
        }
        Ok(_) => None,
        Err(e) => {
            eprintln!("VIper: could not auto-sync shared saves from {}: {e}", best.path);
            None
        }
    }
}

/// Opens a directory in the OS file manager (creating it first if missing).
pub fn open_folder(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("cannot open Explorer: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("cannot open Finder: {e}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("cannot open file manager: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let id = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "viper-saves-test-{}-{}-{id}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(path: &Path, content: &[u8]) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn scan_save_sources_finds_dedupes_and_filters_empty() {
        let root = tmp("scan");
        let local = root.join("local");
        let game = root.join("game");
        let prog = root.join("prog");

        let victory_data = local.join("victory").join("data");
        let darner_data = local.join("darner").join("data");
        let larp_empty = local.join("larp").join("data");
        let larp_game = game.join("runtimes").join("larp").join("Larp").join("data");
        let custom_larp_exe = root.join("custom-larp").join("bin").join("larp.exe");
        let custom_larp_data = root.join("custom-larp").join("data");

        std::fs::create_dir_all(&victory_data).unwrap(); // active even when empty
        std::fs::create_dir_all(&larp_empty).unwrap(); // non-active empty -> should be ignored
        write_file(&darner_data.join("slot0.sav"), b"darner-save");
        write_file(&larp_game.join("sub").join("slot1.sav"), b"larp-save-data");
        write_file(&custom_larp_exe, b"");
        write_file(&custom_larp_data.join("profile.bin"), b"12345");

        let saved = vec![RuntimeEntry {
            id: "my-larp".into(),
            name: "My LARP".into(),
            kind: RuntimeKind::Victory {
                path: custom_larp_exe.display().to_string(),
            },
        }];

        let found = scan_save_sources_in(
            Some(&local),
            Some(&victory_data),
            &saved,
            Some(&game),
            &prog,
        );

        // Expect victory (active, empty), darner, larp_game, custom_larp (4 total; larp_empty omitted).
        assert_eq!(found.len(), 4, "found: {found:?}");
        assert!(found[0].is_active, "active folder should sort first");
        assert_eq!(found[0].file_count, 0);

        let paths: Vec<PathBuf> = found.iter().map(|s| canonical_key(Path::new(&s.path))).collect();
        assert!(paths.contains(&canonical_key(&victory_data)));
        assert!(paths.contains(&canonical_key(&darner_data)));
        assert!(paths.contains(&canonical_key(&larp_game)));
        assert!(paths.contains(&canonical_key(&custom_larp_data)));
        assert!(!paths.contains(&canonical_key(&larp_empty)));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn import_saves_creates_backup_and_copies_recursively() {
        let root = tmp("import");
        let src = root.join("src");
        let dst = root.join("dst");
        let backups = root.join("backups");

        write_file(&src.join("save1.bin"), b"new-save-1");
        write_file(&src.join("nested").join("save2.bin"), b"new-save-2");
        write_file(&dst.join("old.bin"), b"old-save");
        write_file(&dst.join("nested").join("old2.bin"), b"old-nested");

        // Same directory should be rejected.
        assert!(import_saves_from_with_backups(&src, &src, &backups).is_err());

        // Empty source should be rejected.
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(import_saves_from_with_backups(&empty, &dst, &backups).is_err());

        // Real import should back up dst first, then copy src recursively.
        let summary = import_saves_from_with_backups(&src, &dst, &backups).unwrap();
        assert_eq!(summary.files_copied, 2);
        let backup = summary.backup_path.expect("should create backup when dst is non-empty");
        assert!(backup.starts_with(&backups));
        assert_eq!(std::fs::read(backup.join("old.bin")).unwrap(), b"old-save");
        assert_eq!(
            std::fs::read(backup.join("nested").join("old2.bin")).unwrap(),
            b"old-nested"
        );
        assert_eq!(std::fs::read(dst.join("save1.bin")).unwrap(), b"new-save-1");
        assert_eq!(
            std::fs::read(dst.join("nested").join("save2.bin")).unwrap(),
            b"new-save-2"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn auto_seed_copies_non_destructively_only_when_shared_is_empty() {
        let root = tmp("autoseed");
        let local = root.join("local");
        let game = root.join("game");
        let prog = root.join("prog");

        let shared = local.join("VIper").join("data");
        let darner = local.join("darner").join("data");
        write_file(&darner.join("slot0.sav"), b"darner-progress");
        write_file(&darner.join("meta").join("info.txt"), b"v1");

        // First call seeds into missing/empty shared dir.
        let seeded = maybe_auto_seed_shared_saves_in(
            Some(&local),
            &shared,
            &[],
            Some(&game),
            &prog,
        );
        assert_eq!(seeded, Some(2));
        assert_eq!(std::fs::read(shared.join("slot0.sav")).unwrap(), b"darner-progress");
        assert_eq!(std::fs::read(shared.join("meta").join("info.txt")).unwrap(), b"v1");
        // Original Darner saves remain intact.
        assert_eq!(std::fs::read(darner.join("slot0.sav")).unwrap(), b"darner-progress");

        // Second call does nothing because shared dir is no longer older than Darner.
        let seeded_again = maybe_auto_seed_shared_saves_in(
            Some(&local),
            &shared,
            &[],
            Some(&game),
            &prog,
        );
        assert_eq!(seeded_again, None);

        // If another runtime (e.g. LARP) has a strictly newer save, auto-sync backs up
        // shared_dir and copies the newer save over.
        let larp = game.join("runtimes").join("larp").join("Larp").join("data");
        let newer_file = larp.join("slot0.sav");
        write_file(&newer_file, b"larp-newer-progress");
        let future = SystemTime::now() + std::time::Duration::from_secs(60);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&newer_file)
            .unwrap()
            .set_modified(future)
            .unwrap();

        let synced = maybe_auto_seed_shared_saves_in(
            Some(&local),
            &shared,
            &[],
            Some(&game),
            &prog,
        );
        assert_eq!(synced, Some(1));
        assert_eq!(std::fs::read(shared.join("slot0.sav")).unwrap(), b"larp-newer-progress");
        let backups_dir = local.join("VIper").join("save-backups");
        let backup_count = std::fs::read_dir(&backups_dir).unwrap().count();
        assert_eq!(backup_count, 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn active_saves_dir_respects_share_toggle_and_runtime() {
        let root = tmp("active-dir");
        let local = root.join("local");
        let prog = root.join("prog");

        // share_saves = true always returns shared dir
        assert_eq!(
            active_saves_dir_in(Some(&local), true, Some("managed:darner"), &[], None, &prog),
            Some(local.join("VIper").join("data"))
        );

        // share_saves = false uses runtime-specific dirs
        assert_eq!(
            active_saves_dir_in(Some(&local), false, Some("managed:darner"), &[], None, &prog),
            Some(local.join("darner").join("data"))
        );
        assert_eq!(
            active_saves_dir_in(Some(&local), false, Some("managed:larp"), &[], None, &prog),
            Some(prog.join("runtimes").join("larp").join("Larp").join("data"))
        );
        assert_eq!(
            active_saves_dir_in(Some(&local), false, Some("managed:larp-amd"), &[], None, &prog),
            Some(prog.join("runtimes").join("larp-amd").join("data"))
        );
        assert_eq!(
            active_saves_dir_in(Some(&local), false, Some("managed:revictory"), &[], None, &prog),
            Some(local.join("victory").join("data"))
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
