//! Automatic patching of external `victory.exe` runtimes so VIctory's `RETAIL_BUILD` whole-file
//! BLAKE3 hash check accepts VIper's patched game executable (enabling 1440p, DLSS, and build
//! identification on any upstream `victory.exe` without modifying the user's original binary).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Whole-file BLAKE3 hex hash of the unmodified retail game executable checked by VIctory.
pub const RETAIL_BUILD: &str =
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

const CACHE_PREFIX: &str = ".victory.viper-";
const CACHE_SUFFIX: &str = ".exe";
const CACHE_DIR_PREFIX: &str = ".viper-rt-";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Result of preparing an external `victory.exe` runtime for a given game executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Original runtime can be launched as-is (either the game exe already matches `RETAIL_BUILD`
    /// or the runtime binary does not contain `RETAIL_BUILD`).
    Unchanged(PathBuf),
    /// Reused an up-to-date cached patched copy of the runtime.
    Cached(PathBuf),
    /// Wrote a fresh patched copy of the runtime, replacing `replacements` occurrences of
    /// `RETAIL_BUILD`.
    Patched { path: PathBuf, replacements: usize },
}

/// Computes the 64-character lowercase ASCII hex BLAKE3 digest of `path` by streaming it.
pub fn blake3_hex_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// The four 16-char pieces of a 64-char hash, as written and character-reversed. Runtimes keep
/// [`RETAIL_BUILD`] whole, by its 16-char prefix (LARP's vehicle controls and watchdog), or split:
/// VODKA stores it as reversed 32-char halves, so the whole hash never appears there and patching
/// only the prefix left it half-patched.
fn hash_pieces(hash: &[u8]) -> Vec<Vec<u8>> {
    let mut pieces: Vec<Vec<u8>> = hash.chunks(16).map(|c| c.to_vec()).collect();
    let reversed: Vec<Vec<u8>> = pieces.iter().map(|p| p.iter().rev().copied().collect()).collect();
    pieces.extend(reversed);
    pieces
}

/// Returns `true` if `bytes` carries [`RETAIL_BUILD`]: whole, or any of its 16-char pieces (as
/// written or reversed).
pub fn contains_retail_hash(bytes: &[u8]) -> bool {
    find_next(bytes, 0, RETAIL_BUILD.as_bytes()).is_some()
        || hash_pieces(RETAIL_BUILD.as_bytes()).iter().any(|p| find_next(bytes, 0, p).is_some())
}

/// Returns `true` if `bytes` natively honors `DARNER_ALLOW_MODDED=1` or `VICTORY_ALLOW_MODDED=1`
/// so VIper can run the runtime executable untouched without creating a per-mod-hash copy
/// (keeping GPU driver and runtime shader caches intact when mod DLLs change).
pub fn supports_allow_modded_env(bytes: &[u8]) -> bool {
    find_next(bytes, 0, b"DARNER_ALLOW_MODDED").is_some()
        || find_next(bytes, 0, b"VICTORY_ALLOW_MODDED").is_some()
        || find_next(bytes, 0, b"LARP_ALLOW_MODDED").is_some()
}

/// Replaces every non-overlapping occurrence of [`RETAIL_BUILD`] (64-byte full hex) with
/// `new_hash_hex`, then every remaining 16-char piece of it (as written or reversed: LARP's
/// standalone prefix, VODKA's reversed halves) with the matching piece of `new_hash_hex`,
/// returning the total number of replacements made.
pub fn patch_bytes(bytes: &mut [u8], new_hash_hex: &str) -> Result<usize, String> {
    let needle = RETAIL_BUILD.as_bytes();
    let replacement = new_hash_hex.as_bytes();
    if replacement.len() != needle.len()
        || !replacement
            .iter()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(format!(
            "invalid replacement BLAKE3 hex hash (expected {} lowercase hex chars)",
            needle.len()
        ));
    }
    if replacement == needle {
        return Ok(0);
    }
    let mut count = 0;
    let mut pos = 0;
    while let Some(found) = find_next(bytes, pos, needle) {
        bytes[found..found + needle.len()].copy_from_slice(replacement);
        count += 1;
        pos = found + needle.len();
    }
    // Then every 16-char piece left over, as written or reversed, each by its own replacement
    // piece: LARP's standalone prefix, and VODKA's reversed 32-char halves (all four pieces).
    for (piece, with) in hash_pieces(needle).iter().zip(hash_pieces(replacement)) {
        let mut at = 0;
        while let Some(found) = find_next(bytes, at, piece) {
            bytes[found..found + piece.len()].copy_from_slice(&with);
            count += 1;
            at = found + piece.len();
        }
    }
    Ok(count)
}

fn find_next(haystack: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    let first = *needle.first()?;
    let mut pos = start;
    while pos + needle.len() <= haystack.len() {
        let rel = haystack[pos..].iter().position(|&b| b == first)?;
        let idx = pos + rel;
        if idx + needle.len() > haystack.len() {
            return None;
        }
        if &haystack[idx..idx + needle.len()] == needle {
            return Some(idx);
        }
        pos = idx + 1;
    }
    None
}

/// Default writable fallback directory when the directory beside `victory.exe` is not writable:
/// `%LOCALAPPDATA%\VIper\runtimes` (or `<program_dir>\runtimes` if `LOCALAPPDATA` is unset).
fn fallback_cache_dir(program_dir: &Path) -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join("VIper").join("runtimes"))
        .unwrap_or_else(|| program_dir.join("runtimes"))
}

/// Bumped whenever [`patch_bytes`] patches more than before, so copies patched by an older VIper
/// are made again instead of reused (`-p2`: all four hash pieces, for VODKA).
const PATCH_GENERATION: &str = "-p2";

fn cache_dir_name(rt_hash_hex: &str, game_hash_hex: &str) -> String {
    format!(
        "{CACHE_DIR_PREFIX}{}-{}{PATCH_GENERATION}",
        &rt_hash_hex[..16],
        &game_hash_hex[..16]
    )
}

/// Copies a sibling `D3D12/` directory (if present next to the original runtime) into `dest_dir`
/// so Windows' relative `D3D12SDKPath` (`.\D3D12\D3D12Core.dll`) keeps working when the cached
/// runtime lives in a content-addressed subfolder with its original `.exe` basename.
fn mirror_d3d12_dir(src_parent: Option<&Path>, dest_dir: &Path) {
    let Some(src_parent) = src_parent else {
        return;
    };
    let src_d3d12 = src_parent.join("D3D12");
    if !src_d3d12.is_dir() {
        return;
    }
    let dst_d3d12 = dest_dir.join("D3D12");
    if std::fs::create_dir_all(&dst_d3d12).is_err() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&src_d3d12) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            let dst = dst_d3d12.join(entry.file_name());
            if !dst.exists() {
                let _ = std::fs::copy(&p, &dst);
            }
        }
    }
}

/// Largest side file copied when a hard link cannot be made (another volume): bigger ones are left
/// out rather than duplicated.
const MAX_SIDE_COPY: u64 = 64 << 20;

/// Makes everything beside the original runtime available beside its patched copy in `dest_dir`:
/// `D3D12/` copied ([`mirror_d3d12_dir`]), every other file hard-linked (copied when small and a
/// link cannot be made) and every other folder linked (a junction on Windows, a symlink
/// elsewhere). Runtimes look for side files beside their own executable (`SDL3.dll`,
/// `streamline\`, `bindings.ini`, `mods\`, `ultrawide\`, `xinput1_4.dll`, ...), which for the
/// copy is `dest_dir`. A file the original folder has replaces a different one in `dest_dir`
/// (such as a default `bindings.ini` the runtime wrote there before), so the original folder's
/// files win. Best effort: what cannot be mirrored is left out.
fn mirror_runtime_dir(src_parent: Option<&Path>, dest_dir: &Path, exe_name: &std::ffi::OsStr) {
    mirror_d3d12_dir(src_parent, dest_dir);
    let Some(src_parent) = src_parent else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(src_parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name == exe_name
            || name_str.eq_ignore_ascii_case("D3D12")
            || name_str.starts_with(CACHE_DIR_PREFIX)
            || name_str.starts_with(CACHE_PREFIX)
        {
            continue;
        }
        let src = entry.path();
        let dst = dest_dir.join(&name);
        if src == dest_dir {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&src) else {
            continue;
        };
        if meta.is_dir() {
            if std::fs::symlink_metadata(&dst).is_err() {
                link_dir(&src, &dst);
            }
        } else if meta.is_file() {
            mirror_side_file(&src, &meta, &dst);
        }
    }
}

fn mirror_side_file(src: &Path, meta: &std::fs::Metadata, dst: &Path) {
    if let Ok(d) = std::fs::symlink_metadata(dst) {
        let same = d.is_file() && d.len() == meta.len() && d.modified().ok() == meta.modified().ok();
        if same || d.is_dir() {
            return;
        }
        if std::fs::remove_file(dst).is_err() {
            return; // in use by a running copy
        }
    }
    if std::fs::hard_link(src, dst).is_err() && meta.len() <= MAX_SIDE_COPY {
        let _ = std::fs::copy(src, dst);
    }
}

/// Links folder `dst` to `src`: a junction on Windows (no rights needed), a symlink elsewhere.
fn link_dir(src: &Path, dst: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if std::os::windows::fs::symlink_dir(src, dst).is_ok() {
            return;
        }
        let _ = std::process::Command::new("cmd")
            .arg("/C")
            .raw_arg(format!("mklink /J \"{}\" \"{}\" >nul 2>&1", dst.display(), src.display()))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .status();
    }
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink(src, dst);
    }
}

fn is_valid_cached_file(path: &Path, expected_len: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == expected_len)
}

/// Resolves wrapper executables to their underlying VIctory-compatible engine binary when a user
/// picks a launcher exe from a packaged runtime folder (for example `Kelvaroq.exe` or
/// `kelvaroq-cli.exe` -> `native/kelvaroq-engine.exe`).
pub fn resolve_runtime_exe(rt: &Path) -> PathBuf {
    if let Some(dir) = rt.parent() {
        let engine = dir.join("native").join("kelvaroq-engine.exe");
        if engine.is_file() && engine != rt {
            return engine;
        }
    }
    rt.to_path_buf()
}

/// Prepares `rt` (`victory.exe`) to run `game_exe`:
///
/// - If `game_exe`'s BLAKE3 hash already equals [`RETAIL_BUILD`] (unpatched), returns `rt` as-is.
/// - If `rt` does not contain [`RETAIL_BUILD`], returns `rt` as-is.
/// - Otherwise returns a cached patched copy keyed by `(rt BLAKE3, game_exe BLAKE3)`.
///
/// The cached copy is placed beside `rt` first so Windows' `D3D12SDKPath` (`.\D3D12\D3D12Core.dll`)
/// and any side-by-side DLLs next to `victory.exe` continue to resolve automatically. If `rt`'s
/// directory is not writable, it falls back to `%LOCALAPPDATA%\VIper\runtimes` (or
/// `<program_dir>\runtimes`).
pub fn prepare(rt: &Path, game_exe: &Path, program_dir: &Path) -> Result<Outcome, String> {
    let fallback = fallback_cache_dir(program_dir);
    prepare_with_fallback(rt, game_exe, &fallback)
}

fn prepare_with_fallback(
    rt: &Path,
    game_exe: &Path,
    fallback_dir: &Path,
) -> Result<Outcome, String> {
    let game_hash = blake3_hex_file(game_exe)?;
    if game_hash == RETAIL_BUILD {
        return Ok(Outcome::Unchanged(rt.to_path_buf()));
    }

    let mut rt_bytes =
        std::fs::read(rt).map_err(|e| format!("cannot read {}: {e}", rt.display()))?;
    // Modern Darner and VIctory honor DARNER_ALLOW_MODDED=1 / VICTORY_ALLOW_MODDED=1 natively.
    // Launching the original runtime binary untouched avoids creating a new `.victory.viper-*.exe`
    // every time a mod DLL changes, which otherwise invalidates GPU driver & runtime shader caches.
    if supports_allow_modded_env(&rt_bytes) {
        if let Some(dir) = rt.parent().filter(|p| !p.as_os_str().is_empty()) {
            cleanup_stale(dir, "");
        }
        return Ok(Outcome::Unchanged(rt.to_path_buf()));
    }
    if !contains_retail_hash(&rt_bytes) {
        return Ok(Outcome::Unchanged(rt.to_path_buf()));
    }

    let rt_hash = blake3::hash(&rt_bytes).to_hex();
    let dir_name = cache_dir_name(rt_hash.as_str(), &game_hash);
    let exe_name = rt
        .file_name()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| std::ffi::OsStr::new("victory.exe"));
    let expected_len = rt_bytes.len() as u64;

    let primary_dir = rt.parent().map(|p| {
        if p.as_os_str().is_empty() {
            Path::new(".")
        } else {
            p
        }
    });

    if let Some(dir) = primary_dir {
        let candidate_dir = dir.join(&dir_name);
        let candidate = candidate_dir.join(exe_name);
        if is_valid_cached_file(&candidate, expected_len) {
            mirror_runtime_dir(primary_dir, &candidate_dir, exe_name);
            return Ok(Outcome::Cached(candidate));
        }
    }
    let fallback_sub = fallback_dir.join(&dir_name);
    let fallback_candidate = fallback_sub.join(exe_name);
    if is_valid_cached_file(&fallback_candidate, expected_len) {
        mirror_runtime_dir(primary_dir, &fallback_sub, exe_name);
        return Ok(Outcome::Cached(fallback_candidate));
    }

    let replacements = patch_bytes(&mut rt_bytes, &game_hash)?;

    if let Some(dir) = primary_dir {
        let dest_dir = dir.join(&dir_name);
        if std::fs::create_dir_all(&dest_dir).is_ok() {
            let dest = dest_dir.join(exe_name);
            if write_atomic_unique(&dest, &rt_bytes, expected_len).is_ok() {
                mirror_runtime_dir(primary_dir, &dest_dir, exe_name);
                cleanup_stale(dir, &dir_name);
                return Ok(Outcome::Patched {
                    path: dest,
                    replacements,
                });
            }
        }
    }

    std::fs::create_dir_all(&fallback_sub)
        .map_err(|e| format!("cannot create {}: {e}", fallback_sub.display()))?;
    write_atomic_unique(&fallback_candidate, &rt_bytes, expected_len)?;
    mirror_runtime_dir(primary_dir, &fallback_sub, exe_name);
    cleanup_stale(fallback_dir, &dir_name);
    Ok(Outcome::Patched {
        path: fallback_candidate,
        replacements,
    })
}

/// Atomically writes `data` to `dest` via a process/sequence-unique sibling temp file so concurrent
/// or interrupted writes never leave a corrupted executable.
fn write_atomic_unique(dest: &Path, data: &[u8], expected_len: u64) -> Result<(), String> {
    let parent = dest
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", dest.display()))?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(
        "{CACHE_PREFIX}{}.{seq}.tmp",
        std::process::id()
    ));
    std::fs::write(&tmp, data).map_err(|e| viper_patch::fetch::format_io_error("cannot write", &tmp, &e))?;
    match std::fs::rename(&tmp, dest) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            // Another process may have raced to create the exact same content-addressed file.
            if is_valid_cached_file(dest, expected_len) {
                Ok(())
            } else {
                Err(viper_patch::fetch::format_io_error("cannot place", dest, &e))
            }
        }
    }
}

/// Best-effort removal of older patched runtime copies in `dir` (ignoring files that are in use).
fn cleanup_stale(dir: &Path, keep_name: &str) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str == keep_name {
            continue;
        }
        if name_str.starts_with(CACHE_PREFIX) && name_str.ends_with(CACHE_SUFFIX) {
            let _ = std::fs::remove_file(entry.path());
        } else if name_str.starts_with(CACHE_DIR_PREFIX) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "viper-victory-patch-{tag}-{}-{seq}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
                if let Ok(entries) = std::fs::read_dir(&self.0) {
                    for e in entries.flatten() {
                        let _ = std::fs::set_permissions(
                            e.path(),
                            std::fs::Permissions::from_mode(0o755),
                        );
                    }
                }
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fake_victory_binary(occurrences: usize) -> Vec<u8> {
        let mut out = b"MZ\x90\x00fake-victory-header".to_vec();
        for i in 0..occurrences {
            out.extend_from_slice(format!("---section-{i}---").as_bytes());
            out.extend_from_slice(RETAIL_BUILD.as_bytes());
            out.extend_from_slice(b"\x00\x00padding");
        }
        out
    }

    #[test]
    fn patch_bytes_replaces_all_occurrences_preserving_length() {
        let new_hash = blake3::hash(b"modded-game-exe").to_hex().to_string();
        let mut buf = fake_victory_binary(2);
        let orig_len = buf.len();

        let count = patch_bytes(&mut buf, &new_hash).unwrap();
        assert_eq!(count, 2);
        assert_eq!(buf.len(), orig_len);
        assert!(!contains_retail_hash(&buf));
        assert_eq!(
            buf.windows(64)
                .filter(|w| *w == new_hash.as_bytes())
                .count(),
            2
        );
    }

    #[test]
    fn patch_bytes_replaces_full_and_short_prefix_hashes() {
        let new_hash = blake3::hash(b"modded-larp-exe").to_hex().to_string();
        let mut buf = fake_victory_binary(2);
        buf.extend_from_slice(b"---vehicle-controls---");
        buf.extend_from_slice(&RETAIL_BUILD.as_bytes()[..16]);
        buf.extend_from_slice(b"\x00\x00---watchdog---");
        buf.extend_from_slice(&RETAIL_BUILD.as_bytes()[..16]);
        let orig_len = buf.len();

        let count = patch_bytes(&mut buf, &new_hash).unwrap();
        assert_eq!(count, 4);
        assert_eq!(buf.len(), orig_len);
        assert!(!contains_retail_hash(&buf));
        assert!(find_next(&buf, 0, &RETAIL_BUILD.as_bytes()[..16]).is_none());
        assert_eq!(
            buf.windows(64)
                .filter(|w| *w == new_hash.as_bytes())
                .count(),
            2
        );
        // 2 inside the 64-byte replacements + 2 standalone 16-byte prefixes = 4
        assert_eq!(
            buf.windows(16)
                .filter(|w| *w == &new_hash.as_bytes()[..16])
                .count(),
            4
        );
    }

    #[test]
    fn patch_bytes_replaces_all_four_pieces_of_split_hashes() {
        // VODKA stores the hash as reversed 32-char halves: the whole hash never appears, and
        // patching only the 16-char prefix left it half-patched.
        let old = RETAIL_BUILD.as_bytes();
        let new_hash = blake3::hash(b"modded-game-exe").to_hex().to_string();
        let new = new_hash.as_bytes();
        let rev = |s: &[u8]| s.iter().rev().copied().collect::<Vec<u8>>();
        // Swapped halves, then each half with its characters reversed.
        let mut buf = b"a=".to_vec();
        buf.extend_from_slice(&old[32..]);
        buf.extend_from_slice(&old[..32]);
        buf.extend_from_slice(b";b=");
        buf.extend_from_slice(&rev(&old[..32]));
        buf.extend_from_slice(&rev(&old[32..]));
        buf.extend_from_slice(b";");
        assert!(find_next(&buf, 0, old).is_none(), "no whole hash in the fixture");
        assert!(contains_retail_hash(&buf), "the pieces are found");
        let len = buf.len();
        let count = patch_bytes(&mut buf, &new_hash).unwrap();
        assert_eq!(count, 8, "every 16-char piece, as written and reversed");
        assert_eq!(buf.len(), len);
        let mut want = b"a=".to_vec();
        want.extend_from_slice(&new[32..]);
        want.extend_from_slice(&new[..32]);
        want.extend_from_slice(b";b=");
        want.extend_from_slice(&rev(&new[..32]));
        want.extend_from_slice(&rev(&new[32..]));
        want.extend_from_slice(b";");
        assert_eq!(buf, want);
        assert!(!contains_retail_hash(&buf), "no piece of the retail hash is left");
    }

    #[test]
    fn cache_dirs_carry_the_patch_generation() {
        // Copies patched by an older VIper (prefix only) are not reused.
        let name = cache_dir_name(&"a".repeat(64), &"b".repeat(64));
        assert_eq!(name, format!(".viper-rt-{}-{}-p2", "a".repeat(16), "b".repeat(16)));
    }

    #[test]
    fn patch_bytes_handles_zero_occurrences_and_rejects_bad_hash() {
        let mut buf = b"no hash here at all".to_vec();
        let valid = "a".repeat(64);
        assert_eq!(patch_bytes(&mut buf, &valid).unwrap(), 0);
        assert!(patch_bytes(&mut buf, "too-short").is_err());
        assert!(patch_bytes(&mut buf, &"A".repeat(64)).is_err());
        assert!(patch_bytes(&mut buf, &"g".repeat(64)).is_err());
    }

    #[test]
    fn prepare_skips_when_runtime_has_no_retail_hash() {
        let tmp = TempDir::new("no-hash");
        let rt = tmp.0.join("victory.exe");
        let exe = tmp.0.join("game.viper");
        let fallback = tmp.0.join("fallback");
        std::fs::write(&rt, b"MZ custom runtime without retail hash").unwrap();
        std::fs::write(&exe, b"modded game bytes").unwrap();

        let out = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        assert_eq!(out, Outcome::Unchanged(rt));
    }

    #[test]
    fn prepare_patches_beside_runtime_and_reuses_cache() {
        let tmp = TempDir::new("cache-reuse");
        let rt_dir = tmp.0.join("rt");
        let fallback = tmp.0.join("fallback");
        std::fs::create_dir_all(&rt_dir).unwrap();
        let rt = rt_dir.join("victory.exe");
        let exe = tmp.0.join("game.viper");
        let rt_orig = fake_victory_binary(2);
        std::fs::write(&rt, &rt_orig).unwrap();
        std::fs::write(&exe, b"modded game v1").unwrap();

        // First call creates a patched copy beside rt without touching rt.
        let first = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        let patched_path = match &first {
            Outcome::Patched { path, replacements } => {
                assert_eq!(*replacements, 2);
                assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("victory.exe"));
                assert_eq!(path.parent().and_then(|p| p.parent()), Some(rt_dir.as_path()));
                path.clone()
            }
            other => panic!("expected Patched, got {other:?}"),
        };
        assert_eq!(std::fs::read(&rt).unwrap(), rt_orig, "original victory.exe must not be modified");

        let expected_hash = blake3_hex_file(&exe).unwrap();
        let patched_bytes = std::fs::read(&patched_path).unwrap();
        assert_eq!(patched_bytes.len(), rt_orig.len());
        assert!(!contains_retail_hash(&patched_bytes));
        assert_eq!(
            patched_bytes
                .windows(64)
                .filter(|w| *w == expected_hash.as_bytes())
                .count(),
            2
        );

        // Second call with unchanged inputs reuses the cached file.
        let second = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        assert_eq!(second, Outcome::Cached(patched_path.clone()));

        // Updating the modded game exe regenerates the cached copy and removes the stale one.
        std::fs::write(&exe, b"modded game v2").unwrap();
        let third = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        let new_path = match &third {
            Outcome::Patched { path, replacements } => {
                assert_eq!(*replacements, 2);
                assert_ne!(path, &patched_path);
                path.clone()
            }
            other => panic!("expected Patched after game exe change, got {other:?}"),
        };
        assert!(!patched_path.exists(), "stale cached copy should be cleaned up");
        assert!(new_path.is_file());

        // Updating victory.exe also regenerates the cached copy and removes the previous one.
        std::fs::write(&rt, fake_victory_binary(3)).unwrap();
        let fourth = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        match &fourth {
            Outcome::Patched { path, replacements } => {
                assert_eq!(*replacements, 3);
                assert_ne!(path, &new_path);
                assert!(!new_path.exists(), "stale cached copy should be cleaned up");
            }
            other => panic!("expected Patched after victory.exe change, got {other:?}"),
        }
    }

    #[test]
    fn patched_copy_sees_the_runtimes_side_files_and_folders() {
        let tmp = TempDir::new("side-files");
        let rt_dir = tmp.0.join("GTA_6_vodka");
        let fallback = tmp.0.join("fallback");
        std::fs::create_dir_all(rt_dir.join("streamline")).unwrap();
        std::fs::create_dir_all(rt_dir.join("ultrawide")).unwrap();
        std::fs::write(rt_dir.join("streamline").join("sl.interposer.dll"), b"sl").unwrap();
        std::fs::write(rt_dir.join("SDL3.dll"), b"sdl").unwrap();
        std::fs::write(rt_dir.join("bindings.ini"), b"player's bindings").unwrap();
        let rt = rt_dir.join("vodka.exe");
        std::fs::write(&rt, fake_victory_binary(1)).unwrap();
        let exe = tmp.0.join("game.viper");
        std::fs::write(&exe, b"modded game").unwrap();

        let Outcome::Patched { path, .. } = prepare_with_fallback(&rt, &exe, &fallback).unwrap() else {
            panic!("expected Patched");
        };
        let copy_dir = path.parent().unwrap().to_path_buf();
        assert_eq!(std::fs::read(copy_dir.join("SDL3.dll")).unwrap(), b"sdl");
        assert_eq!(
            std::fs::read(copy_dir.join("streamline").join("sl.interposer.dll")).unwrap(),
            b"sl"
        );
        assert!(copy_dir.join("ultrawide").is_dir());
        // The patched exe is not replaced by the original, and the copy folder is not mirrored
        // into itself.
        assert!(!contains_retail_hash(&std::fs::read(&path).unwrap()));
        assert!(!copy_dir.join(copy_dir.file_name().unwrap()).exists());

        // A default bindings.ini the runtime wrote into the copy gives way to the player's.
        std::fs::remove_file(copy_dir.join("bindings.ini")).unwrap();
        std::fs::write(copy_dir.join("bindings.ini"), b"defaults").unwrap();
        assert_eq!(
            prepare_with_fallback(&rt, &exe, &fallback).unwrap(),
            Outcome::Cached(path.clone())
        );
        assert_eq!(std::fs::read(copy_dir.join("bindings.ini")).unwrap(), b"player's bindings");

        // Removing the copy removes the links, never what they point at.
        std::fs::remove_dir_all(&copy_dir).unwrap();
        assert!(rt_dir.join("streamline").join("sl.interposer.dll").is_file());
        assert_eq!(std::fs::read(rt_dir.join("bindings.ini")).unwrap(), b"player's bindings");
    }

    #[cfg(unix)]
    #[test]
    fn prepare_falls_back_when_runtime_dir_is_read_only() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new("readonly-fallback");
        let rt_dir = tmp.0.join("readonly-rt");
        let fallback = tmp.0.join("fallback");
        std::fs::create_dir_all(&rt_dir).unwrap();
        let rt = rt_dir.join("victory.exe");
        let exe = tmp.0.join("game.viper");
        std::fs::write(&rt, fake_victory_binary(2)).unwrap();
        std::fs::write(&exe, b"modded game bytes").unwrap();

        std::fs::set_permissions(&rt_dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let first = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        let patched_path = match &first {
            Outcome::Patched { path, replacements } => {
                assert_eq!(*replacements, 2);
                assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("victory.exe"));
                assert_eq!(path.parent().and_then(|p| p.parent()), Some(fallback.as_path()));
                path.clone()
            }
            other => panic!("expected fallback Patched, got {other:?}"),
        };

        // Subsequent call finds the cached file in the fallback dir.
        let second = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        assert_eq!(second, Outcome::Cached(patched_path));
    }

    #[test]
    fn resolve_runtime_exe_unwraps_kelvaroq_wrapper() {
        let tmp = TempDir::new("kelvaroq-wrap");
        let wrapper = tmp.0.join("Kelvaroq.exe");
        let native_dir = tmp.0.join("native");
        std::fs::create_dir_all(&native_dir).unwrap();
        let engine = native_dir.join("kelvaroq-engine.exe");
        std::fs::write(&wrapper, b"gui").unwrap();
        std::fs::write(&engine, b"engine").unwrap();

        assert_eq!(resolve_runtime_exe(&wrapper), engine);
        assert_eq!(resolve_runtime_exe(&engine), engine);

        let plain = tmp.0.join("other").join("victory.exe");
        assert_eq!(resolve_runtime_exe(&plain), plain);
    }

    #[test]
    fn prepare_skips_when_runtime_supports_allow_modded_env() {
        let tmp = TempDir::new("allow-modded-env");
        let rt = tmp.0.join("viper-darner.exe");
        let exe = tmp.0.join("game.viper");
        let fallback = tmp.0.join("fallback");

        let mut rt_bytes = fake_victory_binary(1);
        rt_bytes.extend_from_slice(b"DARNER_ALLOW_MODDED");
        std::fs::write(&rt, &rt_bytes).unwrap();
        std::fs::write(&exe, b"modded game v1").unwrap();

        let outcome = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        assert_eq!(outcome, Outcome::Unchanged(rt.clone()));
    }

    #[test]
    fn prepare_preserves_larp_exe_basename_for_nvidia_profile() {
        let tmp = TempDir::new("larp-basename");
        let rt_dir = tmp.0.join("bin");
        let fallback = tmp.0.join("fallback");
        std::fs::create_dir_all(&rt_dir).unwrap();
        let rt = rt_dir.join("larp.exe");
        let exe = tmp.0.join("game.viper");
        std::fs::write(&rt, fake_victory_binary(1)).unwrap();
        std::fs::write(&exe, b"modded game bytes").unwrap();

        let outcome = prepare_with_fallback(&rt, &exe, &fallback).unwrap();
        match outcome {
            Outcome::Patched { path, replacements } => {
                assert_eq!(replacements, 1);
                assert_eq!(path.file_name().and_then(|n| n.to_str()), Some("larp.exe"));
                assert_eq!(path.parent().and_then(|p| p.parent()), Some(rt_dir.as_path()));
            }
            other => panic!("expected Patched, got {other:?}"),
        }
    }
}
