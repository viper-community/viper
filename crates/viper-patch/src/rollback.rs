//! Mod rollback, pins and update channels.
//!
//! **Backups.** Whenever the launcher or the store writes a new build of a mod over the one in the
//! mods folder (an update, a migration to the mod that replaced it, a newer built-in copy), the
//! build that was there is copied first to `mods/.backups/<stem>/<time>-<sha>/` with a
//! `backup.toml` recording its file name, version and SHA-256 (and its settings page,
//! `<stem>.ui.html`, when it had one). The last [`KEEP_PER_MOD`] builds of each mod are kept,
//! and all backups together stay under [`BUDGET`] (the oldest go first). Settings
//! (`mods/<stem>.toml`, `mods/<package>/settings.toml`) are the player's and are never copied,
//! moved or rewritten: a rolled-back mod reads the same settings.
//!
//! **Rolling back** ([`restore`]) checks the backup against its recorded SHA-256 and size (a
//! damaged backup is deleted, never restored), keeps the build being replaced as a backup too,
//! writes the old build over the copy the player uses (a turned-off mod stays off) and **pins**
//! it.
//!
//! **Pins** (`mods/.mod-channels.toml`, by file name): a pinned mod is never updated, replaced or
//! re-seeded automatically and shows no update, until the player unpins it or asks for the update
//! by hand.
//!
//! **Channels** (same file): a mod the player opted into beta versions for (or every mod, with the
//! beta default on) gets the store's beta build when there is one newer than the stable release
//! (see [`crate::signed::StoreMod::on_channel`]). Turning beta off never downgrades: the beta
//! build stays until a stable release passes it (or the player rolls back).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fetch::write_atomic;
use crate::mods;
use crate::signed::sha256_hex;

/// Where backups are kept, inside the mods folder (a dot folder: never linked).
pub const BACKUP_DIR: &str = ".backups";
/// Builds kept per mod.
pub const KEEP_PER_MOD: usize = 2;
/// Most bytes all backups together may take.
pub const BUDGET: u64 = 192 << 20;
/// Largest build backed up.
const MAX_ONE: u64 = 64 << 20;
const RECORD: &str = "backup.toml";
const UI_FILE: &str = "ui.html";
const PREFS_FILE: &str = ".mod-channels.toml";

/// One kept build of a mod.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    /// The DLL's file name in `mods/`.
    pub file: String,
    /// Its version as the launcher knew it ("unknown" when it didn't).
    pub version: String,
    pub sha256: String,
    pub size: u64,
    /// Milliseconds since 1970 when it was kept.
    pub saved: u64,
    /// Store id, when known.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Kept when the mod was swapped for this one (the store retired it into another mod).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub replaced_by: String,
    /// Its settings page (`<stem>.ui.html`) was kept too.
    #[serde(default)]
    pub has_ui: bool,
    /// The backup's folder.
    #[serde(skip)]
    pub dir: PathBuf,
}

/// A mod held at the build the player rolled back to.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub version: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
}

/// `mods/.mod-channels.toml`: update channels and pins.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    /// Beta versions for every mod without its own choice (off by default).
    #[serde(default)]
    pub beta_default: bool,
    /// Per store id: beta versions on or off.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub beta: BTreeMap<String, bool>,
    /// Per lower-case DLL file name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pinned: BTreeMap<String, Pin>,
}

impl Prefs {
    pub fn load(game_dir: &Path) -> Self {
        std::fs::read_to_string(mods::dir(game_dir).join(PREFS_FILE))
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, game_dir: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        write_atomic(&mods::dir(game_dir).join(PREFS_FILE), text.as_bytes())
    }

    /// Whether store mod `id` follows the beta channel.
    pub fn wants_beta(&self, id: &str) -> bool {
        self.beta.get(id).copied().unwrap_or(self.beta_default)
    }

    /// The pin on DLL `file`, if any.
    pub fn pin(&self, file: &str) -> Option<&Pin> {
        self.pinned.get(&file.to_ascii_lowercase())
    }
}

/// The pin on DLL `file` in `game_dir`'s mods folder, if any.
pub fn pinned(game_dir: &Path, file: &str) -> Option<Pin> {
    Prefs::load(game_dir).pin(file).cloned()
}

/// Pins DLL `file` at `version`.
pub fn pin(game_dir: &Path, file: &str, pin: Pin) -> Result<(), String> {
    let mut p = Prefs::load(game_dir);
    p.pinned.insert(file.to_ascii_lowercase(), pin);
    p.save(game_dir)
}

/// Unpins DLL `file`. Returns whether it was pinned.
pub fn unpin(game_dir: &Path, file: &str) -> Result<bool, String> {
    let mut p = Prefs::load(game_dir);
    let was = p.pinned.remove(&file.to_ascii_lowercase()).is_some();
    if was {
        p.save(game_dir)?;
    }
    Ok(was)
}

/// Turns beta versions on or off for store mod `id`.
pub fn set_beta(game_dir: &Path, id: &str, on: bool) -> Result<(), String> {
    let mut p = Prefs::load(game_dir);
    p.beta.insert(id.to_string(), on);
    p.save(game_dir)
}

/// Turns beta versions on or off for every mod without its own choice.
pub fn set_beta_default(game_dir: &Path, on: bool) -> Result<(), String> {
    let mut p = Prefs::load(game_dir);
    p.beta_default = on;
    p.save(game_dir)
}

fn stem(file: &str) -> &str {
    file.strip_suffix(".dll").or_else(|| file.strip_suffix(".DLL")).unwrap_or(file)
}

fn root(game_dir: &Path) -> PathBuf {
    mods::dir(game_dir).join(BACKUP_DIR)
}

fn mod_root(game_dir: &Path, file: &str) -> PathBuf {
    root(game_dir).join(stem(file).to_ascii_lowercase())
}

/// The copy of DLL `file` the player uses: `file`, else `file.disabled`.
pub fn player_copy(game_dir: &Path, file: &str) -> Option<PathBuf> {
    let d = mods::dir(game_dir);
    [d.join(file), d.join(format!("{file}.disabled"))].into_iter().find(|p| p.is_file())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn read_dir_backups(dir: &Path) -> Vec<Backup> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Backup> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter_map(|p| {
            let mut b: Backup = toml::from_str(&std::fs::read_to_string(p.join(RECORD)).ok()?).ok()?;
            if crate::signed::check_mod_file(&b.file).is_err() || !p.join(&b.file).is_file() {
                return None;
            }
            b.dir = p;
            Some(b)
        })
        .collect();
    out.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| b.dir.cmp(&a.dir)));
    out
}

/// The kept builds of DLL `file`, newest first.
pub fn list(game_dir: &Path, file: &str) -> Vec<Backup> {
    read_dir_backups(&mod_root(game_dir, file))
        .into_iter()
        .filter(|b| b.file.eq_ignore_ascii_case(file))
        .collect()
}

/// Every kept build, newest first.
pub fn list_all(game_dir: &Path) -> Vec<Backup> {
    let Ok(rd) = std::fs::read_dir(root(game_dir)) else {
        return Vec::new();
    };
    let mut out: Vec<Backup> = rd.flatten().flat_map(|e| read_dir_backups(&e.path())).collect();
    out.sort_by_key(|b| std::cmp::Reverse(b.saved));
    out
}

/// What a backup is labelled with.
pub struct Label<'a> {
    pub version: &'a str,
    pub id: &'a str,
    pub replaced_by: &'a str,
}

/// Keeps the copy of DLL `file` the player uses as a backup (see the module docs), unless that
/// exact build is kept already. Returns the backup, `None` when there is no copy.
pub fn keep(game_dir: &Path, file: &str, label: Label<'_>) -> Result<Option<Backup>, String> {
    crate::signed::check_mod_file(file)?;
    let Some(src) = player_copy(game_dir, file) else { return Ok(None) };
    let data = std::fs::read(&src).map_err(|e| crate::fetch::format_io_error("cannot read", &src, &e))?;
    if data.len() as u64 > MAX_ONE {
        return Ok(None);
    }
    let sha = sha256_hex(&data);
    if let Some(b) = list(game_dir, file).into_iter().find(|b| b.sha256.eq_ignore_ascii_case(&sha)) {
        return Ok(Some(b));
    }
    let saved = now_ms();
    let dir = mod_root(game_dir, file).join(format!("{saved}-{}", &sha[..12]));
    std::fs::create_dir_all(&dir).map_err(|e| crate::fetch::format_io_error("cannot create", &dir, &e))?;
    write_atomic(&dir.join(file), &data)?;
    let ui = mods::dir(game_dir).join(format!("{}.ui.html", stem(file)));
    let has_ui = std::fs::copy(&ui, dir.join(UI_FILE)).is_ok();
    let b = Backup {
        file: file.to_string(),
        version: if label.version.trim().is_empty() {
            "unknown".into()
        } else {
            label.version.trim().into()
        },
        sha256: sha,
        size: data.len() as u64,
        saved,
        id: label.id.into(),
        replaced_by: label.replaced_by.into(),
        has_ui,
        dir,
    };
    let text = toml::to_string(&b).map_err(|e| e.to_string())?;
    write_atomic(&b.dir.join(RECORD), text.as_bytes())?;
    prune(game_dir, file);
    Ok(Some(b))
}

/// [`keep`] for an update about to write build `new_sha256` of `file`: nothing when the player's
/// copy already is that build. A backup that can't be made is logged; it never stops the update.
pub fn keep_before_replace(game_dir: &Path, file: &str, new_sha256: &str, label: Label<'_>, log: fn(&str)) {
    let Some(src) = player_copy(game_dir, file) else { return };
    if std::fs::read(&src).is_ok_and(|b| sha256_hex(&b).eq_ignore_ascii_case(new_sha256)) {
        return;
    }
    if let Err(e) = keep(game_dir, file, label) {
        log(&format!("VIper: could not keep the previous build of {file} for rollback: {e}"));
    }
}

/// Keeps the last [`KEEP_PER_MOD`] builds of `file` and all backups under [`BUDGET`].
fn prune(game_dir: &Path, file: &str) {
    for b in list(game_dir, file).into_iter().skip(KEEP_PER_MOD) {
        let _ = std::fs::remove_dir_all(&b.dir);
    }
    let mut all = list_all(game_dir);
    let mut total: u64 = all.iter().map(|b| b.size).sum();
    while total > BUDGET {
        let Some(oldest) = all.pop() else { break };
        total -= oldest.size;
        let _ = std::fs::remove_dir_all(&oldest.dir);
    }
}

/// Deletes kept builds with one of `sha256s` (builds the store withdrew: never offered back).
pub fn forget_builds(game_dir: &Path, sha256s: &[String]) {
    for b in list_all(game_dir) {
        if sha256s.iter().any(|h| h.eq_ignore_ascii_case(&b.sha256)) {
            let _ = std::fs::remove_dir_all(&b.dir);
        }
    }
}

/// Rolls DLL `file` back to its kept build `sha256` and pins it (see the module docs).
/// `current_version` labels the build being replaced, which is kept as a backup too. Returns the
/// build restored.
pub fn restore(game_dir: &Path, file: &str, sha256: &str, current_version: &str) -> Result<Backup, String> {
    crate::signed::check_mod_file(file)?;
    let b = list(game_dir, file)
        .into_iter()
        .find(|b| b.sha256.eq_ignore_ascii_case(sha256))
        .ok_or_else(|| format!("no kept build of {file} with that SHA-256"))?;
    let data = std::fs::read(b.dir.join(&b.file)).map_err(|e| format!("cannot read the kept build of {file}: {e}"))?;
    if data.len() as u64 != b.size || !sha256_hex(&data).eq_ignore_ascii_case(&b.sha256) {
        let _ = std::fs::remove_dir_all(&b.dir);
        return Err(format!(
            "the kept build of {file} (v{}) does not match its recorded SHA-256; it was deleted, not restored",
            b.version
        ));
    }
    let d = mods::dir(game_dir);
    let on = d.join(file);
    let off = d.join(format!("{file}.disabled"));
    let (dest, other) = if !on.exists() && off.exists() { (off, on) } else { (on, off) };
    let same = std::fs::read(&dest).is_ok_and(|h| sha256_hex(&h).eq_ignore_ascii_case(&b.sha256));
    if !same {
        keep(
            game_dir,
            file,
            Label {
                version: current_version,
                id: &b.id,
                replaced_by: "",
            },
        )?;
        write_atomic(&dest, &data)?;
    }
    if other.exists() {
        let _ = std::fs::remove_file(&other);
    }
    if b.has_ui {
        if let Ok(ui) = std::fs::read(b.dir.join(UI_FILE)) {
            let _ = write_atomic(&d.join(format!("{}.ui.html", stem(file))), &ui);
        }
    }
    // The signed store's record follows the build, so its update check reads the right version.
    if let Ok(mut st) = crate::store::State::load(game_dir) {
        let mut changed = false;
        for i in st.installed.values_mut().filter(|i| i.file.eq_ignore_ascii_case(file)) {
            i.version = b.version.clone();
            i.sha256 = b.sha256.clone();
            changed = true;
        }
        if changed {
            st.save(game_dir)?;
        }
    }
    pin(
        game_dir,
        file,
        Pin {
            version: b.version.clone(),
            sha256: b.sha256.clone(),
            id: b.id.clone(),
        },
    )?;
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("viper-rollback-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(mods::dir(&d)).unwrap();
        d
    }

    fn label(v: &str) -> Label<'_> {
        Label {
            version: v,
            id: "coords",
            replaced_by: "",
        }
    }

    fn put(d: &Path, name: &str, data: &[u8]) {
        std::fs::write(mods::dir(d).join(name), data).unwrap();
    }

    #[test]
    fn keeps_the_last_two_builds_and_never_the_settings() {
        let d = tmp("keep");
        put(&d, "viper_coords.toml", b"[keys]\nshow = \"F5\"\n");
        for (i, v) in ["0.1.0", "0.2.0", "0.3.0"].iter().enumerate() {
            put(&d, "viper_coords.dll", format!("build {i}").as_bytes());
            keep_before_replace(&d, "viper_coords.dll", "new", label(v), |_| {});
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let kept = list(&d, "viper_coords.dll");
        assert_eq!(kept.iter().map(|b| b.version.as_str()).collect::<Vec<_>>(), ["0.3.0", "0.2.0"]);
        assert!(!kept[0].dir.join("viper_coords.toml").exists());
        // The same build twice is kept once.
        keep(&d, "viper_coords.dll", label("0.3.0")).unwrap();
        assert_eq!(list(&d, "viper_coords.dll").len(), 2);
        // Nothing to keep when the player's copy is already the new build.
        let sha = sha256_hex(b"build 2");
        put(&d, "viper_coords.dll", b"build 2");
        keep_before_replace(&d, "viper_coords.dll", &sha, label("0.3.0"), |_| {});
        assert_eq!(list(&d, "viper_coords.dll").len(), 2);
        // Backups are never linked: they sit in a dot folder.
        assert_eq!(mods::scan_files(&d).unwrap().len(), 1);
    }

    #[test]
    fn restore_checks_the_hash_keeps_the_current_build_and_pins() {
        let d = tmp("restore");
        put(&d, "viper_coords.dll.disabled", b"old build");
        put(&d, "viper_coords.ui.html", b"<title>old</title>");
        put(&d, "viper_coords.toml", b"mine");
        let old = keep(&d, "viper_coords.dll", label("0.1.0")).unwrap().unwrap();
        put(&d, "viper_coords.dll.disabled", b"new build");
        put(&d, "viper_coords.ui.html", b"<title>new</title>");

        let b = restore(&d, "viper_coords.dll", &old.sha256, "0.2.0").unwrap();
        assert_eq!(b.version, "0.1.0");
        let m = mods::dir(&d);
        // Off stays off, the page comes back, settings untouched.
        assert_eq!(std::fs::read(m.join("viper_coords.dll.disabled")).unwrap(), b"old build");
        assert!(!m.join("viper_coords.dll").exists());
        assert_eq!(std::fs::read(m.join("viper_coords.ui.html")).unwrap(), b"<title>old</title>");
        assert_eq!(std::fs::read(m.join("viper_coords.toml")).unwrap(), b"mine");
        // The newer build is kept, so the player can go forward again.
        let kept = list(&d, "viper_coords.dll");
        assert!(kept.iter().any(|k| k.version == "0.2.0" && k.sha256 == sha256_hex(b"new build")));
        let p = pinned(&d, "VIPER_COORDS.DLL").unwrap();
        assert_eq!((p.version.as_str(), p.id.as_str()), ("0.1.0", "coords"));
        assert!(unpin(&d, "viper_coords.dll").unwrap());
        assert!(pinned(&d, "viper_coords.dll").is_none());
    }

    #[test]
    fn a_damaged_backup_is_never_restored() {
        let d = tmp("damaged");
        put(&d, "viper_coords.dll", b"old build");
        let old = keep(&d, "viper_coords.dll", label("0.1.0")).unwrap().unwrap();
        put(&d, "viper_coords.dll", b"new build");
        std::fs::write(old.dir.join("viper_coords.dll"), b"tampered").unwrap();
        let e = restore(&d, "viper_coords.dll", &old.sha256, "0.2.0").unwrap_err();
        assert!(e.contains("does not match"), "{e}");
        assert_eq!(std::fs::read(mods::dir(&d).join("viper_coords.dll")).unwrap(), b"new build");
        assert!(pinned(&d, "viper_coords.dll").is_none());
        assert!(list(&d, "viper_coords.dll").is_empty());
    }

    #[test]
    fn withdrawn_builds_are_forgotten() {
        let d = tmp("revoked");
        put(&d, "viper_coords.dll", b"bad build");
        keep(&d, "viper_coords.dll", label("0.1.0")).unwrap();
        forget_builds(&d, &[sha256_hex(b"bad build").to_uppercase()]);
        assert!(list(&d, "viper_coords.dll").is_empty());
    }

    #[test]
    fn beta_choice_falls_back_to_the_default() {
        let d = tmp("prefs");
        let p = Prefs::load(&d);
        assert!(!p.wants_beta("coords"));
        set_beta_default(&d, true).unwrap();
        set_beta(&d, "coords", false).unwrap();
        let p = Prefs::load(&d);
        assert!(p.wants_beta("other") && !p.wants_beta("coords"));
    }
}
