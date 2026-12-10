//! The VIctory-NVIDIA settings the game starts with (`apps/victory/src/play.rs` at the pinned
//! commit), plus full support for VIctory's in-game F1 settings menu (`victory-settings.txt`).
//!
//! Settings saved from the in-game F1 menu live in `%LOCALAPPDATA%\victory\victory-settings.txt`
//! and override the defaults on every launch (including "Save and Restart").

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// VIctory-NVIDIA's default NVIDIA RTX settings (excluding resolution/DLSS/FPS/menu keys, which
/// are resolved from defaults + `%LOCALAPPDATA%\victory\victory-settings.txt`).
const SET: &[(&str, &str)] = &[
    // Submission and copy machinery
    ("VICTORY_THIN", "1"),
    ("VICTORY_JOIN_PARTS", "8"),
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_CARD_AWAKE", "1"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_MAP_THREADS", "1"),
    // Shader writes into big write-combined copies stay on the card
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
    // The title's page-mapping copies kept without Windows views
    ("VICTORY_SOFT_VIEWS", "copies"),
    // Textures
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_RIPE_BLOCKS", "0"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    ("VICTORY_TEXTURE_CATCHUP", "0"),
    ("VICTORY_TEXTURE_STAGE_MS", "16"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"),
    ("VICTORY_POOL_SMALL", "0"),
    ("VICTORY_TABLED_REREAD", "1"),
    ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    // Descriptor heaps' records
    ("VICTORY_HEAP_SYNC_FIRST", "1"),
    ("VICTORY_SYNC_IN_PLACE", "1"),
    ("VICTORY_SPANS_QUICK", "1"),
    ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
    // Light without the title's ray tracing
    ("VICTORY_AMBIENT", "0.8"),
    ("VICTORY_AMBIENT_AIR", "1.5"),
    ("VICTORY_AMBIENT_SPECULAR", "1"),
    // Pixel programs keep the console's early depth test
    ("VICTORY_EARLY_DEPTH", "1"),
    // Left out: the decal heap's defragmentation and the heat-haze pass
    ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
    // Pipelines the title makes are written down
    ("VICTORY_PIPELINE_BOOK", "1"),
    // Support both GameInput synthetic Xbox pads and DualSense HID pads simultaneously
    ("VICTORY_GAMEPAD_SHIM", "1"),
    ("VICTORY_DUALSENSE", "1"),
    // The window captures the mouse so it can look and steer without a trip to the F1 menu
    // (a choice saved from F1 still overrides these).
    ("VICTORY_MOUSE_CAPTURE", "1"),
    ("VICTORY_MOUSE_WARP", "1"),
];

/// Path/log settings preserved from the outer environment; every other inherited `VICTORY_*`
/// variable is cleared before applying the resolved set (so F1 "Save and Restart" does not keep
/// stale switches from the previous run).
const KEPT: &[&str] = &[
    "VICTORY_CONFIG",
    "VICTORY_GAME_DIR",
    "VICTORY_CACHE_DIR",
    "VICTORY_DATA_DIR",
    "VICTORY_STREAMLINE_DIR",
    "VICTORY_LOG",
];

const RESOLUTIONS: [&str; 3] = ["1440", "1080to1440", "4k"];
const DLSS_MODES: [&str; 5] = ["off", "dlaa", "quality", "balanced", "performance"];

/// `%LOCALAPPDATA%\victory`, matching VIctory-NVIDIA's own settings/SDK directory.
fn victory_home() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("victory"))
}

fn has_streamline(dir: &Path) -> bool {
    dir.join("sl.interposer.dll").is_file()
}

fn streamline_dir(
    program_dir: &Path,
    game_dir: Option<&Path>,
    runtime_dir: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::var_os("VICTORY_STREAMLINE_DIR").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(dir));
    }
    if let Some(rd) = runtime_dir {
        candidates.push(rd.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
        candidates.push(rd.to_path_buf());
    }
    if let Some(home) = victory_home() {
        candidates.push(home.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
        candidates.push(home.join("nvidia").join("Streamline").join("bin").join("x64"));
    }
    candidates.push(program_dir.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
    candidates.push(program_dir.to_path_buf());
    if let Some(gd) = game_dir {
        candidates.push(gd.join("nvidia-sdk").join("Streamline").join("bin").join("x64"));
        candidates.push(gd.to_path_buf());
    }
    candidates.into_iter().find(|d| has_streamline(d))
}

/// Parses `NAME=value` lines from `%LOCALAPPDATA%\victory\victory-settings.txt`.
fn parse_menu(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(k, _)| {
            k.starts_with("VICTORY_")
                && k.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect()
}

fn resolved_pairs(
    program_dir: &Path,
    exe: &Path,
    runtime_dir: Option<&Path>,
) -> BTreeMap<String, String> {
    let home = victory_home();
    let menu_file = home.as_ref().map(|h| {
        let _ = std::fs::create_dir_all(h);
        h.join("victory-settings.txt")
    });
    let menu: Vec<(String, String)> = menu_file
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| parse_menu(&t))
        .unwrap_or_default();

    let saved = |k: &str| menu.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let series_s = saved("VICTORY_MENU_CONSOLE").is_some_and(|c| c == "series-s");
    let res = saved("VICTORY_MENU_RES").filter(|r| RESOLUTIONS.contains(r)).unwrap_or("1440");
    let dlss = saved("VICTORY_MENU_DLSS").filter(|d| DLSS_MODES.contains(d)).unwrap_or("quality");
    // 0: off; 2 to 6: frames shown for each one rendered (1, from an older file: 2).
    let (mut framegen, mut times) = (false, 2u32);
    if let Some(val) = saved("VICTORY_MENU_FRAMEGEN") {
        let n = val.parse::<u32>().ok().filter(|n| (1..=6).contains(n));
        framegen = n.is_some();
        if let Some(n) = n.filter(|n| *n >= 2) {
            times = n;
        }
    }
    let fps = saved("VICTORY_MENU_FPS")
        .and_then(|f| f.parse::<u32>().ok())
        .filter(|f| (1..=1000).contains(f))
        .unwrap_or(1000);

    let mut s: BTreeMap<String, String> =
        SET.iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect();
    if !series_s {
        match res {
            "1440" => {
                s.insert("VICTORY_NATIVE_1440P".into(), "1".into());
            }
            "1080to1440" => {
                s.insert("VICTORY_RENDER_1080P".into(), "1".into());
            }
            _ => {}
        }
    }

    let streamline = streamline_dir(program_dir, exe.parent(), runtime_dir);
    let (mut dlss_on, mut framegen_x) = (false, None);
    if dlss != "off" {
        if let Some(dir) = streamline {
            dlss_on = true;
            s.insert("VICTORY_DLSS".into(), "1".into());
            s.insert("VICTORY_DLSS_MODE".into(), dlss.to_owned());
            s.insert("VICTORY_STREAMLINE_DIR".into(), dir.to_string_lossy().into_owned());
            let x = if framegen { times } else { 0 };
            framegen_x = Some(x);
            s.insert("VICTORY_FRAMEGEN".into(), "1".into());
            s.insert("VICTORY_FRAMEGEN_X".into(), x.to_string());
            s.insert(
                "VICTORY_TEXTURE_ROOM_PERCENT".into(),
                if framegen { "80" } else { "86" }.into(),
            );
        }
    }
    s.insert(
        "VICTORY_FRAME_INTERVAL_US".into(),
        (1_000_000.0 / f64::from(fps)).round().to_string(),
    );

    // Apply any individual switch overrides saved by the F1 menu.
    for (k, v) in menu.iter().filter(|(k, _)| !k.starts_with("VICTORY_MENU_")) {
        if v.is_empty() {
            s.remove(k);
        } else {
            s.insert(k.clone(), v.clone());
        }
    }

    // Tell VIctory's F1 menu the current resolved choices, where to save, and how to restart.
    s.insert(
        "VICTORY_MENU_CONSOLE".into(),
        if series_s { "series-s" } else { "series-x" }.into(),
    );
    s.insert("VICTORY_MENU_RES".into(), res.to_owned());
    s.insert("VICTORY_MENU_DLSS".into(), if dlss_on { dlss } else { "off" }.into());
    s.insert("VICTORY_MENU_FRAMEGEN".into(), framegen_x.unwrap_or(0).to_string());
    s.insert("VICTORY_MENU_FPS".into(), fps.to_string());
    if let Some(file) = menu_file {
        s.insert("VICTORY_MENU_FILE".into(), file.to_string_lossy().into_owned());
    }
    if let Ok(me) = std::env::current_exe() {
        let quoted_exe = format!("'{}'", exe.to_string_lossy().replace('\'', "''"));
        s.insert("VICTORY_MENU_PLAY".into(), me.to_string_lossy().into_owned());
        s.insert("VICTORY_MENU_ARGS".into(), quoted_exe);
    }

    s
}

/// Applies VIctory-NVIDIA defaults + saved F1 menu settings to `cmd`, clearing stale inherited
/// `VICTORY_*` variables so F1 "Save and Restart" picks up the newly saved file cleanly.
pub fn apply(cmd: &mut Command, program_dir: &Path, exe: &Path, runtime_dir: Option<&Path>) {
    for (k, _) in std::env::vars_os() {
        if let Ok(name) = k.into_string() {
            if name.starts_with("VICTORY_") && !KEPT.contains(&name.as_str()) {
                cmd.env_remove(&name);
            }
        }
    }
    let pairs = resolved_pairs(program_dir, exe, runtime_dir);
    for (name, value) in &pairs {
        cmd.env(name, value);
    }
    println!("VIctory settings: VIctory-NVIDIA tuned set");
}

/// Applies the same resolved settings to the current process for direct `viper --play`
/// invocations (skipped when already launched by `viper.exe` with `VICTORY_MENU_FILE` set).
pub fn apply_current_process(program_dir: &Path, exe: &Path) {
    if std::env::var_os("VICTORY_MENU_FILE").is_some() {
        return;
    }
    let pairs = resolved_pairs(program_dir, exe, None);
    for (name, value) in pairs {
        if std::env::var_os(&name).is_none() {
            // SAFETY: called at process startup before spawning game threads.
            unsafe { std::env::set_var(name, value) };
        }
    }
}
