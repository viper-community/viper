//! Automatic FoxHound `profile.toml` adaptation for VIper-patched game executables.
//!
//! FoxHound v0.8.3+ keeps all title-specific patches and shader metadata in an external
//! `profile.toml` (outside `victory.exe`) and matches the game binary by `[image].blake3`.
//! When VIper patches the game executable, its BLAKE3 digest changes, so FoxHound ignores a stock
//! retail `profile.toml` unless `[image].blake3` matches the patched exe.
//!
//! Rather than shipping any proprietary title profile in VIper, this module locates the user's own
//! `profile.toml`, writes a cached copy with only `[image].blake3` updated to the current patched
//! game exe's digest, links/copies sibling table files (such as `bcpack-tables.bin` and
//! `pipelines.bin`), and returns the cache directory to pass via `VICTORY_TITLE_PROFILE_DIR`.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

use crate::victory_patch::{blake3_hex_file, RETAIL_BUILD};

const PROFILE_FILE: &str = "profile.toml";
const CACHE_PREFIX: &str = "foxhound-profile-";

/// Result of preparing a FoxHound title profile directory for `game_exe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileOutcome {
    /// Reused an up-to-date cached adapted profile directory.
    Cached(PathBuf),
    /// Generated a fresh adapted profile directory from `source`.
    Adapted { dir: PathBuf, source: PathBuf },
}

/// Finds a stock FoxHound `profile.toml` for `rt` / `game_exe` and, if its `[image].blake3`
/// matches [`RETAIL_BUILD`], prepares a VIper-cached profile directory with `[image].blake3`
/// updated to `game_exe`'s BLAKE3 hash.
///
/// Returns `Ok(None)` when `game_exe` is unpatched or no stock FoxHound `profile.toml` is found.
pub fn prepare(
    rt: &Path,
    game_exe: &Path,
    program_dir: &Path,
) -> Result<Option<ProfileOutcome>, String> {
    let cache_root = fallback_cache_dir(program_dir);
    let mut search_dirs = Vec::new();
    if let Some(env_dir) = std::env::var_os("VICTORY_TITLE_PROFILE_DIR").filter(|v| !v.is_empty()) {
        search_dirs.push(PathBuf::from(env_dir));
    }
    if let Some(rt_dir) = rt.parent() {
        search_dirs.push(rt_dir.to_path_buf());
    }
    if let Some(game_dir) = game_exe.parent() {
        search_dirs.push(game_dir.to_path_buf());
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        search_dirs.push(
            PathBuf::from(local)
                .join("foxhound")
                .join("profiles")
                .join(RETAIL_BUILD),
        );
    }
    prepare_in(game_exe, &search_dirs, &cache_root)
}

fn fallback_cache_dir(program_dir: &Path) -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join("VIper").join("profiles"))
        .unwrap_or_else(|| program_dir.join("profiles"))
}

fn prepare_in(
    game_exe: &Path,
    search_dirs: &[PathBuf],
    cache_root: &Path,
) -> Result<Option<ProfileOutcome>, String> {
    let game_hash = blake3_hex_file(game_exe)?;
    if game_hash == RETAIL_BUILD {
        return Ok(None);
    }

    let Some(source_path) = find_stock_profile(search_dirs) else {
        return Ok(None);
    };
    let source_dir = source_path
        .parent()
        .ok_or_else(|| format!("profile path has no parent: {}", source_path.display()))?;
    let source_text = std::fs::read_to_string(&source_path)
        .map_err(|e| format!("cannot read {}: {e}", source_path.display()))?;
    let Some(rewritten) = rewrite_image_blake3(&source_text, &game_hash) else {
        return Ok(None);
    };

    let source_hash = blake3::hash(source_text.as_bytes()).to_hex().to_string();
    let dest_dir = cache_root.join(format!(
        "{CACHE_PREFIX}{}-{}",
        &source_hash[..16],
        &game_hash[..16]
    ));
    let dest_profile = dest_dir.join(PROFILE_FILE);
    let table_files = extract_table_files(&source_text);

    if dest_profile.is_file()
        && std::fs::read_to_string(&dest_profile).ok().as_deref() == Some(rewritten.as_str())
        && table_files.iter().all(|f| dest_dir.join(f).is_file())
    {
        return Ok(Some(ProfileOutcome::Cached(dest_dir)));
    }

    std::fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("cannot create {}: {e}", dest_dir.display()))?;
    for file in &table_files {
        let src = source_dir.join(file);
        if !src.is_file() {
            continue;
        }
        let dst = dest_dir.join(file);
        if dst.is_file() {
            continue;
        }
        if std::fs::hard_link(&src, &dst).is_err() {
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("cannot copy {} to {}: {e}", src.display(), dst.display()))?;
        }
    }
    viper_patch::fetch::write_atomic(&dest_profile, rewritten.as_bytes())?;
    Ok(Some(ProfileOutcome::Adapted {
        dir: dest_dir,
        source: source_path,
    }))
}

fn find_stock_profile(search_dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in search_dirs {
        let candidate = dir.join(PROFILE_FILE);
        if !candidate.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&candidate) else {
            continue;
        };
        if has_retail_image_blake3(&text) {
            return Some(candidate);
        }
    }
    None
}

fn has_retail_image_blake3(text: &str) -> bool {
    let mut in_image = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_image = trimmed == "[image]";
            continue;
        }
        if !in_image {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() == "blake3" {
            let val = v
                .split('#')
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            return val.eq_ignore_ascii_case(RETAIL_BUILD);
        }
    }
    false
}

/// Replaces the `blake3 = "..."` value under `[image]` with `new_hash` (only when it currently
/// equals [`RETAIL_BUILD`]), preserving every other line and newline style verbatim.
pub fn rewrite_image_blake3(text: &str, new_hash: &str) -> Option<String> {
    if new_hash.len() != 64
        || !new_hash
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    let mut in_image = false;
    let mut replaced = false;

    for chunk in text.split_inclusive('\n') {
        let (line, ending) = match chunk.strip_suffix("\r\n") {
            Some(l) => (l, "\r\n"),
            None => match chunk.strip_suffix('\n') {
                Some(l) => (l, "\n"),
                None => (chunk, ""),
            },
        };
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_image = trimmed == "[image]";
            out.push_str(chunk);
            continue;
        }
        if in_image && !replaced {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "blake3" {
                    let (val_part, comment_part) = match v.find('#') {
                        Some(idx) => (&v[..idx], &v[idx..]),
                        None => (v, ""),
                    };
                    let existing = val_part.trim().trim_matches('"').trim_matches('\'');
                    if existing.eq_ignore_ascii_case(RETAIL_BUILD) {
                        out.push_str(k);
                        out.push_str("= \"");
                        out.push_str(new_hash);
                        out.push('"');
                        if !comment_part.is_empty() {
                            out.push(' ');
                            out.push_str(comment_part);
                        }
                        out.push_str(ending);
                        replaced = true;
                        continue;
                    }
                }
            }
        }
        out.push_str(chunk);
    }

    replaced.then_some(out)
}

/// Extracts safe plain filenames referenced by `file = "..."` entries under `[[table]]`.
fn extract_table_files(text: &str) -> Vec<String> {
    let mut in_table = false;
    let mut files = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_table = trimmed == "[[table]]";
            continue;
        }
        if !in_table {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        if k.trim() != "file" {
            continue;
        }
        let name = v
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .trim_matches('\'');
        // Reject path traversal, drives, or streams — only plain sibling filenames.
        if !name.is_empty()
            && !name.contains('/')
            && !name.contains('\\')
            && !name.contains(':')
            && !name.contains("..")
            && !files.iter().any(|f| f == name)
        {
            files.push(name.to_owned());
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_only_image_blake3_and_extracts_safe_table_files() {
        let sample = format!(
            "# comment\nformat = 1\n\n[image]\nblake3 = \"{RETAIL_BUILD}\"\n\n\
             [[table]]\nname = \"bcpack\"\nfile = \"bcpack-tables.bin\"\n\
             [[table]]\nname = \"pipelines\"\nfile = \"pipelines.bin\"\n\
             [[table]]\nname = \"evil\"\nfile = \"../escape.bin\"\n"
        );
        let new_hash = "d36e088c72f80717b1c147db1635aaf86df56e73268c924b7a0e1f637e8982e6";
        let rewritten = rewrite_image_blake3(&sample, new_hash).unwrap();
        assert!(rewritten.contains(&format!("blake3 = \"{new_hash}\"")));
        assert!(!rewritten.contains(RETAIL_BUILD));
        assert_eq!(
            extract_table_files(&sample),
            vec!["bcpack-tables.bin".to_string(), "pipelines.bin".to_string()]
        );
    }

    #[test]
    fn adapts_and_caches_profile_dir_with_sibling_tables() {
        let base = std::env::temp_dir().join(format!("viper-fh-prof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let src_dir = base.join("src");
        let cache_dir = base.join("cache");
        std::fs::create_dir_all(&src_dir).unwrap();

        let game = base.join("game.viper");
        std::fs::write(&game, b"modded-game-exe-bytes").unwrap();
        let expected_hash = blake3_hex_file(&game).unwrap();

        let profile = format!(
            "format = 1\n[image]\nblake3 = \"{RETAIL_BUILD}\"\n[[table]]\nfile = \"bcpack-tables.bin\"\n"
        );
        std::fs::write(src_dir.join("profile.toml"), &profile).unwrap();
        std::fs::write(src_dir.join("bcpack-tables.bin"), b"table-data").unwrap();

        let first = prepare_in(&game, &[src_dir.clone()], &cache_dir)
            .unwrap()
            .expect("should adapt");
        let adapted_dir = match first {
            ProfileOutcome::Adapted { dir, .. } => dir,
            other => panic!("expected Adapted, got {other:?}"),
        };
        let adapted_text = std::fs::read_to_string(adapted_dir.join("profile.toml")).unwrap();
        assert!(adapted_text.contains(&expected_hash));
        assert_eq!(
            std::fs::read(adapted_dir.join("bcpack-tables.bin")).unwrap(),
            b"table-data"
        );

        let second = prepare_in(&game, &[src_dir], &cache_dir)
            .unwrap()
            .expect("should hit cache");
        assert_eq!(second, ProfileOutcome::Cached(adapted_dir));

        let _ = std::fs::remove_dir_all(&base);
    }
}
