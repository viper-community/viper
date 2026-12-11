//! Leila (a Windows fork of larp, every name renamed `larp` -> `leila`, with a launcher of its
//! own): run through VIper with the command and environment its own launcher gives it.
//!
//! Leila ships as one portable launcher, `Leila.exe` (a Tauri app, identifier `dev.tshado.leila`),
//! which carries the engine inside it and unpacks it to `<install>\engine\leila.exe` beside
//! `engine.txt`, `leila.ico`, `SDL3.dll`, `amd\` (FidelityFX), `shader-replace\` and `D3D12\`.
//! `<install>` is `installDir` in the launcher's `%APPDATA%\Leila\config.json`, by default
//! `%LOCALAPPDATA%\Leila`; it also holds `data` (saves and the runtime's own
//! `<title id>\settings.ini`), `cache` and `nvidia` (Streamline, downloaded on NVIDIA cards).
//!
//! The launcher (`launcher/src-tauri/src/launch.rs` upstream) starts
//! `leila.exe play <game>\game_scarlett_master.exe [--series-s] --res <r> --dlss <mode>
//! --fg-type <kind> [--framegen <n>] --fps <n> --set LEILA_<switch>=<v>...` with
//! `LEILA_CACHE_DIR`, `LEILA_DATA_DIR`, `LEILA_FIDELITYFX_DIR` and, when DLSS is wanted and
//! present, `LEILA_STREAMLINE_DIR`. The engine reads `LEILA_*` only (none of LarpCity's `LARP_*`),
//! so VIper's larp defaults never reach it; [`plan`] rebuilds the launcher's command instead.
//! The launcher's own steps before a start (shader preload, the Direct3D 12 download, writing its
//! graphics options into `settings.ini`) are left to it: the engine makes missing pipelines in
//! play, and `settings.ini` keeps what the launcher wrote last.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The launcher's folder name under `%APPDATA%` (its `config.json`) and `%LOCALAPPDATA%` (its
/// default install folder).
const LAUNCHER_DIR: &str = "Leila";
const LAUNCHER_CONFIG: &str = "config.json";
const ENGINE_DIR: &str = "engine";
const ENGINE_EXE: &str = "leila.exe";
/// Written beside the engine when the launcher unpacks it (commit, hash, shader key).
const ENGINE_STAMP: &str = "engine.txt";
/// Written beside the engine by the launcher; the engine sets it as its window icon.
const ENGINE_ICON: &str = "leila.ico";
/// A variable name only a Leila engine (and its launcher, which carries one) has in its bytes.
const BUILD_MARK: &[u8] = b"LEILA_DATA_DIR";
/// The files the launcher checks before it uses its Streamline folder (`download.rs`).
const STREAMLINE_FILES: [&str; 8] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssg.dll",
];
/// The MFG Unlocker build the launcher downloads, by its SHA-256 (`download.rs`).
const MFG_UNLOCKER_DLL: &str = "MFGUnlocker.dll";
const MFG_UNLOCKER_SHA256: &str = "a9b1c01727fa72763bef8f604e44ec165ce1c98272de00719572b766a11cf28f";

/// Whether `exe` is Leila: named `leila*.exe`, an engine the launcher unpacked (`engine.txt` and
/// `leila.ico` beside it), or carrying Leila's `LEILA_*` names (a renamed copy, or its launcher).
pub fn is_leila_runtime(exe: &Path) -> bool {
    let named = exe
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("leila"));
    if named || is_unpacked_engine(exe) {
        return true;
    }
    std::fs::read(exe).is_ok_and(|bytes| has_build_mark(&bytes))
}

fn has_build_mark(bytes: &[u8]) -> bool {
    bytes.windows(BUILD_MARK.len()).any(|w| w == BUILD_MARK)
}

fn is_unpacked_engine(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|d| d.join(ENGINE_STAMP).is_file() && d.join(ENGINE_ICON).is_file())
}

/// The engine to run for the Leila file the player picked: `exe` itself when it is an unpacked
/// engine, else (the downloaded launcher, which only carries the engine) the engine the launcher
/// unpacked into `install`. `None` when the launcher has not unpacked one yet.
pub fn engine_for(exe: &Path, install: &Path) -> Option<PathBuf> {
    if is_unpacked_engine(exe) {
        return Some(exe.to_path_buf());
    }
    let engine = install.join(ENGINE_DIR).join(ENGINE_EXE);
    engine.is_file().then_some(engine)
}

/// The launcher's install folder: `installDir` in its config, else `%LOCALAPPDATA%\Leila`.
pub fn install_dir(config_text: Option<&str>, local_app_data: Option<&Path>) -> Option<PathBuf> {
    let configured = config_text
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|c| c["installDir"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(PathBuf::from));
    configured.or_else(|| local_app_data.map(|l| l.join(LAUNCHER_DIR)))
}

fn this_config_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|a| PathBuf::from(a).join(LAUNCHER_DIR).join(LAUNCHER_CONFIG))
}

fn this_config_text() -> Option<String> {
    this_config_file().and_then(|p| std::fs::read_to_string(p).ok())
}

/// [`install_dir`] with this machine's folders.
pub fn this_install_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from);
    install_dir(this_config_text().as_deref(), local.as_deref())
}

/// The graphics card the launcher plans for: the one with the most video memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Gpu {
    pub name: String,
    /// `NVIDIA`, `AMD`, `Intel` or `Other`, as the launcher names them.
    pub vendor: &'static str,
}

impl Gpu {
    /// The RTX series (`3` for an RTX 3080), the launcher's `rtx_series`.
    fn rtx_series(&self) -> Option<u32> {
        if self.vendor != "NVIDIA" {
            return None;
        }
        let name = self.name.to_uppercase();
        let at = name.find("RTX")? + 3;
        let digits: String = name[at..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse::<u32>().ok().map(|n| n / 1000)
    }
}

#[cfg(windows)]
fn this_gpu() -> Option<Gpu> {
    use crate::runtime_detect::{VENDOR_AMD, VENDOR_INTEL, VENDOR_NVIDIA};
    let profile = crate::system::system_profile();
    let g = crate::runtime_detect::primary_gpu(&profile.adapters)?;
    let vendor = match g.vendor_id {
        VENDOR_NVIDIA => "NVIDIA",
        VENDOR_AMD => "AMD",
        VENDOR_INTEL => "Intel",
        _ => "Other",
    };
    Some(Gpu { name: g.name.trim().to_owned(), vendor })
}

#[cfg(not(windows))]
fn this_gpu() -> Option<Gpu> {
    None
}

/// What VIper adds to the engine's command to start Leila as its launcher would.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    /// `LEILA_*` folder variables, in the order the launcher sets them.
    pub env: Vec<(&'static str, OsString)>,
    /// Flags after `play <game>` (`--series-s`, `--res`, ..., `--set` pairs).
    pub play_args: Vec<String>,
    /// The data folder the engine reads `settings.ini` and saves from.
    pub data_dir: Option<PathBuf>,
    /// The launcher's `config.json` read, if one was.
    pub config_file: Option<PathBuf>,
}

#[cfg(test)]
impl Plan {
    pub fn get(&self, key: &str) -> Option<&OsString> {
        self.env.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }

    /// The value after `flag` in [`Plan::play_args`].
    pub fn arg(&self, flag: &str) -> Option<&str> {
        let i = self.play_args.iter().position(|a| a == flag)?;
        self.play_args.get(i + 1).map(String::as_str)
    }

    pub fn sets(&self) -> Vec<&str> {
        self.play_args
            .windows(2)
            .filter(|w| w[0] == "--set")
            .map(|w| w[1].as_str())
            .collect()
    }
}

/// Reads Leila's launcher config and this PC's card, and builds the [`Plan`] for `engine`.
pub fn plan_for(engine: &Path) -> Plan {
    let config_file = this_config_file();
    let text = config_file.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(PathBuf::from);
    let install = install_of(engine, text.as_deref(), local.as_deref());
    let mut p = plan(engine, install.as_deref(), text.as_deref(), this_gpu().as_ref());
    if text.is_some() {
        p.config_file = config_file;
    }
    p
}

/// The install folder an engine belongs to: the one above its `engine` folder, else the
/// launcher's ([`install_dir`]).
fn install_of(engine: &Path, config_text: Option<&str>, local_app_data: Option<&Path>) -> Option<PathBuf> {
    let rt_dir = engine.parent()?;
    if rt_dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(ENGINE_DIR)) {
        if let Some(parent) = rt_dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            return Some(parent.to_path_buf());
        }
    }
    install_dir(config_text, local_app_data)
}

/// Builds the [`Plan`] for `engine` from `config_text` (the launcher's `config.json`, `None` when
/// it has none: its defaults then), `install` (the launcher's install folder) and `gpu`.
pub fn plan(engine: &Path, install: Option<&Path>, config_text: Option<&str>, gpu: Option<&Gpu>) -> Plan {
    let config: serde_json::Value = config_text
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or(serde_json::Value::Null);
    let o = &config["options"];
    let text = |key: &str, default: &str| -> String {
        o[key].as_str().unwrap_or(default).to_owned()
    };
    let flag = |key: &str, default: bool| o[key].as_bool().unwrap_or(default);
    let number = |key: &str, default: u64| o[key].as_u64().unwrap_or(default);

    let rt_dir = engine.parent().unwrap_or(Path::new(""));
    let mut out = Plan::default();

    // `environment`: the folders, all under the install folder but FidelityFX's (beside the
    // engine), and Streamline's when DLSS is wanted and fully downloaded.
    let upscaler_choice = text("upscaler", "auto");
    let nvidia = gpu.is_some_and(|g| g.vendor == "NVIDIA");
    let wants_dlss = matches!(upscaler_choice.as_str(), "auto" | "dlss") && nvidia;
    let streamline = install.map(|i| i.join("nvidia"));
    let streamline_ready = streamline
        .as_ref()
        .is_some_and(|d| STREAMLINE_FILES.iter().all(|f| d.join(f).is_file()));
    if let Some(install) = install {
        out.env.push(("LEILA_CACHE_DIR", install.join("cache").into()));
        out.env.push(("LEILA_DATA_DIR", install.join("data").into()));
        out.data_dir = Some(install.join("data"));
    }
    out.env.push(("LEILA_FIDELITYFX_DIR", rt_dir.join("amd").into()));
    if wants_dlss && streamline_ready {
        if let Some(ref dir) = streamline {
            out.env.push(("LEILA_STREAMLINE_DIR", dir.clone().into()));
        }
    }

    // `play_args`.
    let series = gpu.and_then(Gpu::rtx_series);
    let dlss_card = series.is_some();
    let upscaler = match upscaler_choice.as_str() {
        "off" => "off",
        "fsr" => "fsr",
        _ if dlss_card && wants_dlss && streamline_ready => "dlss",
        _ => "fsr",
    };
    let quality = {
        let q = text("dlss", "quality");
        if ["dlaa", "quality", "balanced", "performance", "ultraperformance"].contains(&q.as_str()) {
            q
        } else {
            "quality".to_owned()
        }
    };
    let frame_gen = text("frameGen", "off");
    let frame_pacing = text("framePacing", "streamline");
    let wants_mfg = wants_dlss && frame_gen == "dlss" && series == Some(3);
    let mfg_ready = install.is_some_and(|i| {
        let dll = i.join("home").join("mfg-unlocker").join(MFG_UNLOCKER_DLL);
        sha256_hex(&dll).as_deref() == Some(MFG_UNLOCKER_SHA256)
    });
    let dlss = upscaler == "dlss";
    let mode = if dlss { quality.as_str() } else { "off" };

    if text("console", "series-s") == "series-s" {
        out.play_args.push("--series-s".into());
    }
    let res = match text("resolution", "1080").as_str() {
        r @ ("1080" | "1440" | "1080to1440") => r.to_owned(),
        _ => "4k".to_owned(),
    };
    out.play_args.extend(["--res".into(), res]);
    out.play_args.extend(["--dlss".into(), mode.to_owned()]);
    let wants_fg = frame_gen != "off";
    let times = number("frameGenX", 2).clamp(2, 4).to_string();
    let mfg = dlss && wants_mfg && mfg_ready;
    let dlss_framegen = series.is_some_and(|s| s >= 4) || mfg;
    let (kind, framegen) = if !dlss_card {
        ("fsr4", wants_fg.then(|| "2".to_owned()))
    } else if mode != "off" && frame_gen == "dlss" && dlss_framegen {
        ("dlss", Some(times))
    } else if upscaler != "off" && quality != "dlaa" && wants_fg {
        ("fsr", Some("2".to_owned()))
    } else {
        ("auto", None)
    };
    out.play_args.extend(["--fg-type".into(), kind.into()]);
    if let Some(n) = framegen {
        out.play_args.extend(["--framegen".into(), n]);
    }
    let fps_cap = number("fpsCap", 0);
    let fps = if fps_cap == 0 { 1000 } else { fps_cap.clamp(20, 240) };
    out.play_args.extend(["--fps".into(), fps.to_string()]);

    // `switches`, passed as `--set` pairs.
    let mut set = |k: &str, v: &str| out.play_args.extend(["--set".into(), format!("{k}={v}")]);
    set("LEILA_TEXTURE_DETAIL", &number("textureDetail", 0).min(2).to_string());
    set("LEILA_MOD_MENU", if flag("modMenu", true) { "1" } else { "0" });
    set("LEILA_LAUNCHER", "1");
    if flag("hdr", false) {
        set("LEILA_HDR", "1");
    }
    match upscaler {
        "dlss" => {
            if text("dlssModel", "newest") == "classic" {
                set("LEILA_DLSS_PRESET", "E");
            }
        }
        other => {
            set("LEILA_UPSCALER", other);
            if other != "off" {
                set("LEILA_UPSCALER_SCALE", render_scale(&quality));
            }
        }
    }
    if flag("fullscreen", true) {
        set("LEILA_FULLSCREEN", "1");
    }
    if flag("mouseKeyboard", true) {
        set("LEILA_MNK", "1");
    }
    let dlss_ready = wants_dlss && streamline_ready;
    if dlss_ready && wants_mfg && mfg_ready {
        set("LEILA_MFG_UNLOCKER", "1");
    }
    if dlss_ready && frame_gen == "dlss" && series.is_some_and(|s| s >= 4) {
        set("LEILA_FG_BACKEND", if frame_pacing == "leila" { "ngx" } else { "streamline" });
    }
    out
}

/// The render scale for a DLSS quality mode (the launcher's `render_scale`).
fn render_scale(mode: &str) -> &'static str {
    match mode {
        "dlaa" => "1",
        "balanced" => "0.58",
        "performance" => "0.5",
        "ultraperformance" => "0.333",
        _ => "0.667",
    }
}

fn sha256_hex(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(viper_patch::signed::sha256_hex(&bytes))
}

/// Leila's `play` flags ([`Plan::play_args`]), with VIper's performance mode (Series S, 30 FPS)
/// and the player's own custom flags taking precedence (the engine refuses a flag given twice;
/// `--set` pairs may repeat, the last one winning).
pub fn play_flags(flags: &[String], perf_mode: bool, custom_args: &[String]) -> Vec<String> {
    let given = |flag: &str| {
        let prefix = format!("{flag}=");
        custom_args
            .iter()
            .any(|a| a.eq_ignore_ascii_case(flag) || a.to_ascii_lowercase().starts_with(&prefix))
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        let flag = flags[i].as_str();
        if flag == "--series-s" {
            if !given(flag) {
                out.push(flag.to_owned());
            }
            i += 1;
            continue;
        }
        let Some(value) = flags.get(i + 1) else { break };
        i += 2;
        if flag != "--set" && given(flag) {
            continue;
        }
        let value = if flag == "--fps" && perf_mode { "30" } else { value.as_str() };
        out.push(flag.to_owned());
        out.push(value.to_owned());
    }
    if perf_mode && !given("--series-s") && !out.iter().any(|f| f == "--series-s") {
        out.insert(0, "--series-s".into());
    }
    if perf_mode && !given("--fps") && !out.iter().any(|f| f == "--fps") {
        out.extend(["--fps".into(), "30".into()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(tag: &str) -> Self {
            let d = std::env::temp_dir().join(format!(
                "viper-leila-{tag}-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn gpu(name: &str, vendor: &'static str) -> Gpu {
        Gpu { name: name.into(), vendor }
    }

    /// An install folder as the launcher leaves it: the unpacked engine, and Streamline when
    /// `streamline`.
    fn install(t: &Tmp, streamline: bool) -> (PathBuf, PathBuf) {
        let install = t.0.join("Leila");
        let engine = install.join("engine").join("leila.exe");
        touch(&engine);
        touch(&install.join("engine").join("engine.txt"));
        touch(&install.join("engine").join("leila.ico"));
        if streamline {
            for f in STREAMLINE_FILES {
                touch(&install.join("nvidia").join(f));
            }
        }
        (install, engine)
    }

    #[test]
    fn detects_leila_by_name_unpacked_engine_or_its_names() {
        let t = Tmp::new("detect");
        let named = t.0.join("a").join("Leila.exe");
        touch(&named);
        assert!(is_leila_runtime(&named));

        let beside = t.0.join("b").join("runtime.exe");
        touch(&beside);
        assert!(!is_leila_runtime(&beside));
        touch(&t.0.join("b").join("engine.txt"));
        assert!(!is_leila_runtime(&beside), "engine.txt alone is not Leila's");
        touch(&t.0.join("b").join("leila.ico"));
        assert!(is_leila_runtime(&beside));

        let renamed = t.0.join("c").join("larp.exe");
        std::fs::create_dir_all(renamed.parent().unwrap()).unwrap();
        std::fs::write(&renamed, b"MZ....LEILA_CACHE_DIR\0LEILA_DATA_DIR\0...").unwrap();
        assert!(is_leila_runtime(&renamed));

        let larp = t.0.join("d").join("larp.exe");
        std::fs::create_dir_all(larp.parent().unwrap()).unwrap();
        std::fs::write(&larp, b"MZ....LARP_DATA_DIR").unwrap();
        assert!(!is_leila_runtime(&larp));
    }

    #[test]
    fn the_launcher_runs_the_engine_it_unpacked() {
        let t = Tmp::new("engine");
        let launcher = t.0.join("Downloads").join("Leila.exe");
        touch(&launcher);
        let (install, engine) = install(&t, false);
        assert_eq!(engine_for(&launcher, &install), Some(engine.clone()));
        assert_eq!(engine_for(&engine, &t.0.join("elsewhere")), Some(engine.clone()));
        assert_eq!(engine_for(&launcher, &t.0.join("elsewhere")), None);
    }

    #[test]
    fn install_dir_is_the_configured_one_else_local_app_data() {
        let t = Tmp::new("install");
        let local = t.0.join("Local");
        assert_eq!(install_dir(None, Some(&local)), Some(local.join("Leila")));
        assert_eq!(install_dir(Some("{}"), Some(&local)), Some(local.join("Leila")));
        let custom = t.0.join("Games").join("Leila");
        let config = serde_json::json!({ "installDir": custom }).to_string();
        assert_eq!(install_dir(Some(&config), Some(&local)), Some(custom.clone()));
        // An engine knows its own install folder, whatever the config says.
        let engine = t.0.join("Other").join("engine").join("leila.exe");
        assert_eq!(install_of(&engine, Some(&config), Some(&local)), Some(t.0.join("Other")));
        let loose = t.0.join("loose").join("leila.exe");
        assert_eq!(install_of(&loose, Some(&config), Some(&local)), Some(custom));
    }

    #[test]
    fn defaults_match_the_launchers_first_start_on_an_rtx_40() {
        let t = Tmp::new("defaults");
        let (install, engine) = install(&t, true);
        let p = plan(&engine, Some(&install), None, Some(&gpu("NVIDIA GeForce RTX 4080", "NVIDIA")));
        assert_eq!(p.get("LEILA_CACHE_DIR"), Some(&install.join("cache").into_os_string()));
        assert_eq!(p.get("LEILA_DATA_DIR"), Some(&install.join("data").into_os_string()));
        assert_eq!(p.data_dir.as_deref(), Some(install.join("data").as_path()));
        assert_eq!(p.get("LEILA_FIDELITYFX_DIR"), Some(&install.join("engine").join("amd").into_os_string()));
        assert_eq!(p.get("LEILA_STREAMLINE_DIR"), Some(&install.join("nvidia").into_os_string()));
        assert!(p.get("LARP_DATA_DIR").is_none());
        assert_eq!(
            p.play_args[..9],
            s(&["--series-s", "--res", "1080", "--dlss", "quality", "--fg-type", "auto", "--fps", "1000"])[..]
        );
        assert_eq!(
            p.sets(),
            vec!["LEILA_TEXTURE_DETAIL=0", "LEILA_MOD_MENU=1", "LEILA_LAUNCHER=1", "LEILA_FULLSCREEN=1", "LEILA_MNK=1"]
        );
    }

    #[test]
    fn without_streamline_an_nvidia_card_gets_fsr_and_no_streamline_dir() {
        let t = Tmp::new("nosl");
        let (install, engine) = install(&t, false);
        let p = plan(&engine, Some(&install), None, Some(&gpu("NVIDIA GeForce RTX 4080", "NVIDIA")));
        assert!(p.get("LEILA_STREAMLINE_DIR").is_none());
        assert_eq!(p.arg("--dlss"), Some("off"));
        assert_eq!(p.arg("--fg-type"), Some("auto"));
        assert!(p.sets().contains(&"LEILA_UPSCALER=fsr"));
        assert!(p.sets().contains(&"LEILA_UPSCALER_SCALE=0.667"));
    }

    #[test]
    fn an_amd_card_gets_the_fsr4_path_and_its_frame_generation() {
        let t = Tmp::new("amd");
        let (install, engine) = install(&t, true);
        let amd = gpu("AMD Radeon RX 7800 XT", "AMD");
        let p = plan(&engine, Some(&install), None, Some(&amd));
        assert!(p.get("LEILA_STREAMLINE_DIR").is_none());
        assert_eq!(p.arg("--fg-type"), Some("fsr4"));
        assert_eq!(p.arg("--dlss"), Some("off"));
        assert_eq!(p.arg("--framegen"), None);
        let config = r#"{"options":{"frameGen":"fsr"}}"#;
        let p = plan(&engine, Some(&install), Some(config), Some(&amd));
        assert_eq!(p.arg("--framegen"), Some("2"));
    }

    #[test]
    fn reads_the_launchers_saved_options() {
        let t = Tmp::new("config");
        let (install, engine) = install(&t, true);
        let config = serde_json::json!({
            "gameDir": t.0.join("game"),
            "installDir": install,
            "options": {
                "console": "series-x",
                "resolution": "1440",
                "upscaler": "dlss",
                "dlss": "balanced",
                "dlssModel": "classic",
                "frameGen": "dlss",
                "frameGenX": 3,
                "framePacing": "leila",
                "fpsCap": 500,
                "textureDetail": 7,
                "modMenu": false,
                "hdr": true,
                "fullscreen": false,
                "mouseKeyboard": false,
            }
        })
        .to_string();
        let p = plan(&engine, Some(&install), Some(&config), Some(&gpu("NVIDIA GeForce RTX 5090", "NVIDIA")));
        assert!(!p.play_args.iter().any(|a| a == "--series-s"));
        assert_eq!(p.arg("--res"), Some("1440"));
        assert_eq!(p.arg("--dlss"), Some("balanced"));
        assert_eq!(p.arg("--fg-type"), Some("dlss"));
        assert_eq!(p.arg("--framegen"), Some("3"));
        assert_eq!(p.arg("--fps"), Some("240"));
        assert_eq!(
            p.sets(),
            vec![
                "LEILA_TEXTURE_DETAIL=2",
                "LEILA_MOD_MENU=0",
                "LEILA_LAUNCHER=1",
                "LEILA_HDR=1",
                "LEILA_DLSS_PRESET=E",
                "LEILA_FG_BACKEND=ngx",
            ]
        );
    }

    #[test]
    fn an_rtx_30_gets_dlss_frame_generation_only_with_the_mfg_unlocker() {
        let t = Tmp::new("rtx30");
        let (install, engine) = install(&t, true);
        let config = r#"{"options":{"frameGen":"dlss"}}"#;
        let card = gpu("NVIDIA GeForce RTX 3080", "NVIDIA");
        let p = plan(&engine, Some(&install), Some(config), Some(&card));
        // Without it, the launcher's fallback: FSR frame generation over DLSS upscaling.
        assert_eq!(p.arg("--dlss"), Some("quality"));
        assert_eq!(p.arg("--fg-type"), Some("fsr"));
        assert_eq!(p.arg("--framegen"), Some("2"));
        assert!(!p.sets().contains(&"LEILA_MFG_UNLOCKER=1"));
        // A DLL that is not the launcher's build is not used.
        touch(&install.join("home").join("mfg-unlocker").join(MFG_UNLOCKER_DLL));
        let p = plan(&engine, Some(&install), Some(config), Some(&card));
        assert!(!p.sets().contains(&"LEILA_MFG_UNLOCKER=1"));
    }

    #[test]
    fn play_flags_follow_its_launcher_with_viper_and_player_overrides() {
        let flags = s(&["--series-s", "--res", "1440", "--fps", "1000", "--set", "LEILA_MNK=1"]);
        assert_eq!(play_flags(&flags, false, &[]), flags);
        assert_eq!(
            play_flags(&flags, true, &[]),
            s(&["--series-s", "--res", "1440", "--fps", "30", "--set", "LEILA_MNK=1"])
        );
        let series_x = s(&["--res", "4k", "--fps", "120"]);
        assert_eq!(play_flags(&series_x, true, &[]), s(&["--series-s", "--res", "4k", "--fps", "30"]));
        assert_eq!(
            play_flags(&flags, false, &s(&["--fps", "60", "--series-s", "--set", "LEILA_MNK=0"])),
            s(&["--res", "1440", "--set", "LEILA_MNK=1"])
        );
        assert_eq!(play_flags(&[], true, &s(&["--fps=45"])), s(&["--series-s"]));
    }

    #[test]
    fn rtx_series_reads_the_card_name() {
        assert_eq!(gpu("NVIDIA GeForce RTX 4070 Ti", "NVIDIA").rtx_series(), Some(4));
        assert_eq!(gpu("NVIDIA GeForce RTX 3060 Laptop GPU", "NVIDIA").rtx_series(), Some(3));
        assert_eq!(gpu("NVIDIA GeForce GTX 1080", "NVIDIA").rtx_series(), None);
        assert_eq!(gpu("AMD Radeon RTX", "AMD").rtx_series(), None);
    }
}
