//! Key binding management and automatic `F5`–`F12` menu-key assignment for installed mods.
//!
//! Each mod's bindings live in `mods/<stem>.toml` under `[keys]` (embedded by `viper-patch` when
//! linking). The Default Mod (`viper_trainer`) defaults to `F4, M` for its menu and leaves all
//! optional quick actions unbound so `F5`–`F12` stay available for other mods' standardized
//! `"menu"` button (`Mod::mod_menu`).

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashSet;
use std::path::Path;

use viper_rt::config::{Config, SECTION_KEYS};
use viper_rt::keys::{format_bindings, parse_bindings, Chord, Key};

/// Function keys eligible for automatic assignment to newly enabled mods' `"menu"` button.
pub const AUTO_ASSIGN_KEYS: &[&str] = &["F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];

/// Default menu binding for the built-in VIper Trainer (`viper_trainer`).
pub const DEFAULT_TRAINER_MENU_KEYS: &str = "F4, M";

/// Whether `stem` is the built-in Default Mod trainer.
pub fn is_default_trainer(stem: &str) -> bool {
    stem.eq_ignore_ascii_case("viper_trainer")
}

/// Built-in infrastructure mods that have no in-game menu and should not consume an `F#` key.
pub fn is_utility_mod_without_menu(stem: &str) -> bool {
    stem.eq_ignore_ascii_case("viper_kbm") || stem.eq_ignore_ascii_case("viper_hotload")
}

fn read_config(path: &Path) -> Config {
    match std::fs::read_to_string(path) {
        Ok(text) => Config::parse(&text).0,
        Err(_) => Config::default(),
    }
}

fn collect_used_chords(mods_dir: &Path, enabled_stems: &[String]) -> HashSet<Chord> {
    let mut used = HashSet::new();
    // Reserve F1 (VIctory overlay) so it is never auto-assigned.
    used.insert(Chord::new(Key::F1));

    // Also respect any global `[keys]` in `<game_dir>/viper.toml`.
    if let Some(game_dir) = mods_dir.parent() {
        let global_cfg = read_config(&game_dir.join("viper.toml"));
        for (_, v) in global_cfg.section(SECTION_KEYS) {
            if let Ok(chords) = parse_bindings(v) {
                used.extend(chords);
            }
        }
    }

    for stem in enabled_stems {
        let cfg = read_config(&mods_dir.join(format!("{stem}.toml")));
        let mut saw_menu = false;
        for (k, v) in cfg.section(SECTION_KEYS) {
            if k.eq_ignore_ascii_case("menu") {
                saw_menu = true;
            }
            if let Ok(chords) = parse_bindings(v) {
                used.extend(chords);
            }
        }
        if is_default_trainer(stem) && !saw_menu {
            used.insert(Chord::new(Key::F4));
            used.insert(Chord::new(Key::M));
        }
    }
    used
}

fn list_enabled_stems(mods_dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(mods_dir) else {
        return Vec::new();
    };
    let mut stems: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            if name.to_ascii_lowercase().ends_with(".dll") {
                Some(name[..name.len() - 4].to_string())
            } else {
                None
            }
        })
        .collect();
    stems.sort_by_key(|s| s.to_ascii_lowercase());
    stems
}

/// Automatically assigns the next free `F5`–`F12` key to any enabled mod (other than the Default
/// Mod trainer and utility mods) that does not yet have a `keys.menu` entry in `mods/<stem>.toml`.
///
/// An explicit `menu = "none"` entry is respected and never overwritten.
/// Returns `(stem, assigned_key)` for each mod that was assigned a key.
pub fn ensure_auto_assigned_menu_keys(mods_dir: &Path) -> Vec<(String, String)> {
    let enabled = list_enabled_stems(mods_dir);
    if enabled.is_empty() {
        return Vec::new();
    }
    let mut used = collect_used_chords(mods_dir, &enabled);
    let mut assigned = Vec::new();

    for stem in &enabled {
        if is_default_trainer(stem) || is_utility_mod_without_menu(stem) {
            continue;
        }
        let toml_path = mods_dir.join(format!("{stem}.toml"));
        let mut cfg = read_config(&toml_path);
        if cfg.get("keys.menu").is_some() {
            continue;
        }
        let next = AUTO_ASSIGN_KEYS.iter().find_map(|&name| {
            let chord: Chord = name.parse().ok()?;
            (!used.contains(&chord)).then_some((name, chord))
        });
        let Some((key_name, chord)) = next else {
            continue;
        };
        cfg.set("keys.menu", key_name);
        if std::fs::write(&toml_path, cfg.to_toml().as_bytes()).is_ok() {
            used.insert(chord);
            assigned.push((stem.clone(), key_name.to_string()));
        }
    }
    assigned
}

/// Validates and saves `keys.<action> = "<binding>"` into `mods/<stem>.toml`.
///
/// Rejects `F1` (reserved by VIctory's in-game overlay) and malformed chord strings.
/// Returns the normalized binding string (e.g. `"F5"`, `"F4, M"`, or `"none"`).
pub fn set_mod_key_binding(mods_dir: &Path, stem: &str, action: &str, binding: &str) -> Result<String, String> {
    let action = action.trim().to_ascii_lowercase();
    if action.is_empty() || !action.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        return Err(format!("invalid action name `{action}`"));
    }
    let chords = parse_bindings(binding).map_err(|e| format!("invalid key binding `{binding}`: {e}"))?;
    if chords.iter().any(|c| c.key == Key::F1 && !c.ctrl && !c.shift && !c.alt) {
        return Err("F1 is reserved by VIctory's in-game settings overlay; choose another key".to_string());
    }
    let normalized = format_bindings(&chords);
    let _ = std::fs::create_dir_all(mods_dir);
    let toml_path = mods_dir.join(format!("{stem}.toml"));
    let mut cfg = read_config(&toml_path);
    cfg.set(&format!("keys.{action}"), &normalized);
    std::fs::write(&toml_path, cfg.to_toml().as_bytes())
        .map_err(|e| viper_patch::fetch::format_io_error("Could not save key binding", &toml_path, &e))?;
    Ok(normalized)
}

/// Resets `keys.<action>` for `stem` back to its default:
/// - Default Mod `menu`: `"F4, M"`
/// - Other mods' `menu`: removes any override and auto-assigns the next free `F5`–`F12` (or `"none"` if all are taken)
/// - Any other action: `"none"`
pub fn reset_mod_key_binding(mods_dir: &Path, stem: &str, action: &str) -> Result<String, String> {
    let action = action.trim().to_ascii_lowercase();
    if action == "menu" {
        if is_default_trainer(stem) {
            return set_mod_key_binding(mods_dir, stem, "menu", DEFAULT_TRAINER_MENU_KEYS);
        }
        let toml_path = mods_dir.join(format!("{stem}.toml"));
        let mut cfg = read_config(&toml_path);
        cfg.remove("keys.menu");
        let _ = std::fs::create_dir_all(mods_dir);
        std::fs::write(&toml_path, cfg.to_toml().as_bytes())
            .map_err(|e| viper_patch::fetch::format_io_error("Could not reset key binding", &toml_path, &e))?;
        let assigned = ensure_auto_assigned_menu_keys(mods_dir);
        if let Some((_, key)) = assigned.into_iter().find(|(s, _)| s.eq_ignore_ascii_case(stem)) {
            return Ok(key);
        }
        return Ok("none".to_string());
    }
    set_mod_key_binding(mods_dir, stem, &action, "none")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_mods(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("viper-keybinds-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mods = dir.join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        mods
    }

    #[test]
    fn auto_assigns_f5_through_f12_and_respects_explicit_none() {
        let mods = tmp_mods("auto");
        std::fs::write(mods.join("viper_trainer.dll"), b"dll").unwrap();
        std::fs::write(mods.join("viper_kbm.dll"), b"dll").unwrap();
        std::fs::write(mods.join("alpha_mod.dll"), b"dll").unwrap();
        std::fs::write(mods.join("beta_mod.dll"), b"dll").unwrap();
        std::fs::write(mods.join("gamma_mod.dll"), b"dll").unwrap();
        std::fs::write(mods.join("gamma_mod.toml"), "[keys]\nmenu = \"none\"\n").unwrap();

        let assigned = ensure_auto_assigned_menu_keys(&mods);
        assert_eq!(
            assigned,
            vec![
                ("alpha_mod".to_string(), "F5".to_string()),
                ("beta_mod".to_string(), "F6".to_string()),
            ]
        );
        assert!(!mods.join("viper_kbm.toml").exists(), "utility mod skipped");
        assert!(!mods.join("viper_trainer.toml").exists(), "default trainer skipped");
        assert_eq!(read_config(&mods.join("gamma_mod.toml")).get("keys.menu"), Some("none"));

        // Running again is a no-op.
        assert!(ensure_auto_assigned_menu_keys(&mods).is_empty());

        // Enabling another mod gets F7.
        std::fs::write(mods.join("delta_mod.dll"), b"dll").unwrap();
        assert_eq!(
            ensure_auto_assigned_menu_keys(&mods),
            vec![("delta_mod".to_string(), "F7".to_string())]
        );

        let _ = std::fs::remove_dir_all(mods.parent().unwrap());
    }

    #[test]
    fn set_and_reset_validate_and_persist() {
        let mods = tmp_mods("set-reset");
        std::fs::write(mods.join("viper_trainer.dll"), b"dll").unwrap();
        std::fs::write(mods.join("my_mod.dll"), b"dll").unwrap();

        assert!(set_mod_key_binding(&mods, "my_mod", "menu", "F1").is_err(), "F1 reserved");
        assert!(set_mod_key_binding(&mods, "my_mod", "menu", "NotAKey").is_err());

        assert_eq!(set_mod_key_binding(&mods, "my_mod", "menu", "ctrl+f8").unwrap(), "Ctrl+F8");
        assert_eq!(read_config(&mods.join("my_mod.toml")).get("keys.menu"), Some("Ctrl+F8"));

        assert_eq!(reset_mod_key_binding(&mods, "my_mod", "menu").unwrap(), "F5");
        assert_eq!(reset_mod_key_binding(&mods, "viper_trainer", "menu").unwrap(), "F4, M");

        let _ = std::fs::remove_dir_all(mods.parent().unwrap());
    }
}
