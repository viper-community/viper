//! VODKA (a Windows fork of larp with its own `vodka-launcher.exe`): run through VIper with the
//! same environment its own launcher gives it.
//!
//! VODKA's launcher (`launcher/src-tauri/src/process.rs` upstream) starts
//! `vodka.exe run <game> --execute --console <series-s|series-x> [--stream-budget N]
//! [--card-budget N] -- [-skipToIIS]` with `LARP_*` variables built from its
//! `launcher-config.json` (beside the launcher when portable, else
//! `%APPDATA%\app.skuza.vodka`): the data folder (where the runtime keeps saves and its own
//! `<title id>\settings.ini`), the cache folder, the side folders (`dlss`, `fsr`, `xess`,
//! `streamline`, `shader-replace`, `mfg`), `bindings.ini`, and the launch options. VIper used to
//! give a VODKA build none of that: the runtime ran as a Series X (its built-in default, where the
//! launcher's is Series S), read VIper's shared data folder's `settings.ini` (written by
//! LarpCity's runtime, full of keys VODKA does not know), and missed `streamline`, `SDL3.dll`
//! and `bindings.ini`, which it looks for beside its executable (VIper runs a patched copy in a
//! `.viper-rt-*` subfolder). [`plan`] rebuilds the launcher's command from its saved config.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Tauri identifier of VODKA's launcher: its config lives in `%APPDATA%\<this>`.
const LAUNCHER_IDENTIFIER: &str = "app.skuza.vodka";
const LAUNCHER_CONFIG: &str = "launcher-config.json";
const LAUNCHER_EXE: &str = "vodka-launcher.exe";
/// The string every VODKA executable carries (`VODKA-BUILD-ID:<id>;`).
const BUILD_ID_MARK: &[u8] = b"VODKA-BUILD-ID:";
/// The game's title id: the runtime's settings live in `<data dir>\<this>\settings.ini`.
const TITLE_ID: &str = "7952987A";

/// Whether `exe` is a VODKA runtime: named `vodka*.exe`, beside `vodka-launcher.exe`, or carrying
/// VODKA's build id (a renamed copy).
pub fn is_vodka_runtime(exe: &Path) -> bool {
    let named = exe
        .file_name()
        .is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("vodka"));
    if named {
        return true;
    }
    if exe.parent().is_some_and(|d| d.join(LAUNCHER_EXE).is_file()) {
        return true;
    }
    std::fs::read(exe).is_ok_and(|bytes| has_build_id(&bytes))
}

fn has_build_id(bytes: &[u8]) -> bool {
    bytes.windows(BUILD_ID_MARK.len()).any(|w| w == BUILD_ID_MARK)
}

/// The folder VODKA's launcher keeps `launcher-config.json` in, as the launcher picks it: beside
/// the launcher when a config is there (portable), else `F:\UserData\larp-launcher` when
/// `F:\UserData` exists, else `%APPDATA%\app.skuza.vodka`.
pub fn launcher_base(rt_dir: &Path, user_data: Option<&Path>, app_data: Option<&Path>) -> Option<PathBuf> {
    if rt_dir.join(LAUNCHER_CONFIG).is_file() {
        return Some(rt_dir.to_path_buf());
    }
    if let Some(ud) = user_data.filter(|d| d.is_dir()) {
        return Some(ud.join("larp-launcher"));
    }
    app_data.map(|a| a.join(LAUNCHER_IDENTIFIER))
}

/// [`launcher_base`] with this machine's folders.
pub fn this_launcher_base(rt_dir: &Path) -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(PathBuf::from);
    let user_data = cfg!(windows).then(|| PathBuf::from(r"F:\UserData"));
    launcher_base(rt_dir, user_data.as_deref(), app_data.as_deref())
}

/// What VIper adds to the runtime's command to start a VODKA build as its launcher would.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Plan {
    /// `LARP_*` variables, in the order the launcher sets them.
    pub env: Vec<(&'static str, OsString)>,
    /// Flags after `run <game> --execute` (`--console`, budgets).
    pub run_flags: Vec<String>,
    /// The title's own arguments (after `--`).
    pub title_args: Vec<String>,
    /// The data folder the runtime reads `settings.ini` and saves from, when the launcher has one.
    pub data_dir: Option<PathBuf>,
    /// The `launcher-config.json` read, if one was.
    pub config_file: Option<PathBuf>,
}

#[cfg(test)]
impl Plan {
    pub fn get(&self, key: &str) -> Option<&OsString> {
        self.env.iter().find(|(k, _)| *k == key).map(|(_, v)| v)
    }
}

/// Reads VODKA's launcher config for the runtime in `rt_dir` and builds the [`Plan`].
pub fn plan_for(rt_dir: &Path) -> Plan {
    let base = this_launcher_base(rt_dir);
    let config_file = base.as_ref().map(|b| b.join(LAUNCHER_CONFIG));
    let text = config_file.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
    let mut p = plan(rt_dir, base.as_deref(), text.as_deref(), &|k| {
        std::env::var_os(k).filter(|v| !v.is_empty())
    });
    if text.is_some() {
        p.config_file = config_file;
    }
    p
}

/// Builds the [`Plan`] from `config_text` (the launcher's `launcher-config.json`, `None` when it
/// has none: its defaults then, as on its first start) for the runtime in `rt_dir`, `base` being
/// the launcher's folder ([`launcher_base`]) and `env` the outer environment.
pub fn plan(
    rt_dir: &Path,
    base: Option<&Path>,
    config_text: Option<&str>,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Plan {
    let config: serde_json::Value = config_text
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or(serde_json::Value::Null);
    let paths = &config["paths"];
    let launch = &config["launch"];
    let path_of = |key: &str| {
        paths[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let text = |key: &str, default: &str| -> String {
        launch[key].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(default).to_owned()
    };
    let flag = |key: &str, default: bool| launch[key].as_bool().unwrap_or(default);
    let number = |key: &str| launch[key].as_u64();

    let mut out = Plan::default();
    let has_config = config.is_object();

    let game_dir = path_of("gameDir").or_else(|| env("LARP_GAME_DIR").map(PathBuf::from));
    let runtime_dir = |subdir: &str, marker: &str| -> Option<PathBuf> {
        std::iter::once(rt_dir.join(subdir))
            .chain(game_dir.iter().map(|g| g.join("bin").join(subdir)))
            .find(|d| d.join(marker).is_file())
    };

    // Cache: the launcher's (its own default beside its config), else the runtime's default.
    let cache_dir = path_of("cacheDir")
        .or_else(|| env("LARP_CACHE_DIR").map(PathBuf::from))
        .or_else(|| has_config.then(|| base.map(|b| b.join("cache"))).flatten());
    if let Some(dir) = cache_dir {
        out.env.push(("LARP_CACHE_DIR", dir.into()));
    }
    let shader_replace = path_of("shaderReplace")
        .filter(|d| d.is_dir())
        .or_else(|| Some(rt_dir.join("shader-replace")).filter(|d| d.is_dir()));
    if let Some(dir) = shader_replace {
        out.env.push(("LARP_SHADER_REPLACE", dir.into()));
    }
    // Data: the launcher's folder (its `<title>\settings.ini` and saves). Without a launcher config
    // the launcher's default only when it already holds the runtime's settings, else the
    // runtime's own default (`%LOCALAPPDATA%\larp\data`): never VIper's shared folder.
    let data_dir = path_of("dataDir")
        .or_else(|| env("LARP_DATA_DIR").map(PathBuf::from))
        .or_else(|| game_dir.as_ref().map(|g| g.join("data")).filter(|d| d.is_absolute() && d.is_dir()))
        .or_else(|| {
            let d = base?.join("data");
            (has_config || d.join(TITLE_ID).join("settings.ini").is_file()).then_some(d)
        });
    if let Some(ref dir) = data_dir {
        out.env.push(("LARP_DATA_DIR", dir.clone().into()));
    }
    out.data_dir = data_dir.clone();

    out.env.push((
        "LARP_DLSS_PATH",
        runtime_dir("dlss", "nvngx_dlss.dll").unwrap_or_else(|| rt_dir.join("dlss")).into(),
    ));
    out.env.push((
        "LARP_FSR_PATH",
        runtime_dir("fsr", "amd_fidelityfx_loader_dx12.dll")
            .unwrap_or_else(|| rt_dir.join("fsr"))
            .into(),
    ));
    out.env.push((
        "LARP_XESS_PATH",
        runtime_dir("xess", "libxess.dll")
            .or_else(|| runtime_dir("xess", "libxess_fg.dll"))
            .unwrap_or_else(|| rt_dir.join("xess"))
            .into(),
    ));
    let streamline = runtime_dir("streamline", "sl.interposer.dll");
    if let Some(ref dir) = streamline {
        out.env.push(("LARP_STREAMLINE_DIR", dir.clone().into()));
    }
    // SDL3.dll: the runtime looks beside its executable, which under VIper is the patched copy.
    if rt_dir.join("SDL3.dll").is_file() {
        out.env.push(("LARP_SDL_PATH", rt_dir.to_path_buf().into()));
    }
    let bindings = path_of("bindings")
        .or_else(|| env("LARP_MNK_BINDINGS").map(PathBuf::from))
        .or_else(|| game_dir.as_ref().map(|g| g.join("bindings.ini")).filter(|f| f.is_file()))
        .or_else(|| data_dir.as_ref().map(|d| d.join("bindings.ini")).filter(|f| f.is_file()))
        .or_else(|| Some(rt_dir.join("bindings.ini")).filter(|f| f.is_file()));
    if let Some(file) = bindings {
        out.env.push(("LARP_MNK_BINDINGS", file.into()));
    }

    // Frame generation the runtime's settings.ini picks: XeSS's, else the MFG Unlocker the
    // launcher adds over Streamline when it is on (its default) and present.
    let settings = data_dir
        .as_ref()
        .and_then(|d| std::fs::read_to_string(d.join(TITLE_ID).join("settings.ini")).ok())
        .unwrap_or_default();
    let xess_fg = (ini_value(&settings, "frame_generator").as_deref() == Some("xess"))
        .then(|| match ini_value(&settings, "frame_generation").as_deref() {
            Some("2x") => Some("2"),
            Some("3x") => Some("3"),
            Some("4x") => Some("4"),
            _ => None,
        })
        .flatten();
    if let Some(mult) = xess_fg {
        out.env.push(("LARP_XESS_FG", mult.into()));
    } else if flag("useMfgUnlocker", true) && streamline.is_some() {
        let configured = launch["mfgUnlocker"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let mfg = configured.or_else(|| {
            std::iter::once(rt_dir.join("mfg").join("MFGUnlocker.dll"))
                .chain(game_dir.iter().map(|g| g.join("bin").join("mfg").join("MFGUnlocker.dll")))
                .find(|f| f.is_file())
        });
        if let Some(file) = mfg {
            out.env.push(("LARP_MFG_UNLOCKER", file.into()));
        }
    }

    let resolution = text("resolution", "default");
    if resolution != "default" {
        out.env.push(("LARP_RESOLUTION", resolution.into()));
    }
    let preset = text("dlssPreset", "default");
    if preset != "default" {
        out.env.push(("LARP_DLSS_PRESET", preset.into()));
    }
    let int8 = text("dlssInt8", "off");
    if int8 != "off" {
        let dir = runtime_dir("dlss-int8", "dlssg_sm86.dll").unwrap_or_else(|| rt_dir.join("dlss-int8"));
        out.env.push(("LARP_DLSS_INT8", int8.into()));
        out.env.push(("LARP_DLSS_INT8_DIR", dir.into()));
    }
    let owned: Vec<&str> = [("ultimateEdition", "9PN4LLBR8RCH"), ("viceCityPack", "9PLVSSH8849X")]
        .into_iter()
        .filter(|(k, _)| flag(k, false))
        .map(|(_, id)| id)
        .collect();
    if !owned.is_empty() {
        out.env.push(("LARP_OWNED", owned.join(",").into()));
    }
    let workers = number("subrenderWorkers").unwrap_or(8).clamp(5, 8);
    out.env.push(("LARP_RT", "hardware".into()));
    out.env.push(("LARP_SUBRENDER_WORKERS", workers.to_string().into()));
    let on_off = |b: bool| OsString::from(if b { "1" } else { "0" });
    out.env.push(("LARP_LAZY_PIPELINES", on_off(flag("lazyPipelines", false))));
    out.env.push(("LARP_PERF_OVERLAY", on_off(flag("perfOverlay", false))));
    out.env.push(("LARP_ULTRAWIDE", on_off(flag("ultrawide", false))));
    if !flag("allowTearing", true) {
        out.env.push(("LARP_NO_TEARING", "1".into()));
    }
    if flag("vsync", false) {
        out.env.push(("LARP_VSYNC", "1".into()));
    }
    if !flag("asyncCompute", true) {
        out.env.push(("LARP_ASYNC_COMPUTE", "0".into()));
    }
    if flag("weatherFix", false) {
        out.env.push(("LARP_WEATHER_FIX", "1".into()));
    }
    if !flag("dsTriggers", true) {
        out.env.push(("LARP_DS_TRIGGERS", "0".into()));
    }
    if !flag("dsHaptics", true) {
        out.env.push(("LARP_DS_HAPTICS", "0".into()));
    }
    let strength = text("dsTriggerStrength", "strong");
    if matches!(strength.as_str(), "strong" | "medium" | "weak" | "off") {
        out.env.push(("LARP_DS_TRIGGER_STRENGTH", strength.into()));
    }
    let lightbar = text("dsLightbar", "dynamic");
    if lightbar != "dynamic" {
        out.env.push(("LARP_DS_LIGHTBAR", lightbar.into()));
    }
    if let Some(bias) = launch["mipBias"].as_f64() {
        out.env.push(("LARP_MIP_BIAS", format_f32(bias as f32).into()));
    }
    if let Some(gb) = number("dstorageCacheGb") {
        out.env.push(("LARP_DSTORAGE_CACHE_GB", gb.to_string().into()));
    }

    let console = text("console", "series-s");
    let console = if matches!(console.as_str(), "series-x" | "series-s") { console } else { "series-s".into() };
    out.run_flags = vec!["--console".into(), console];
    for (flag_name, key) in [("--stream-budget", "streamBudget"), ("--card-budget", "cardBudget")] {
        if let Some(v) = number(key) {
            out.run_flags.push(flag_name.into());
            out.run_flags.push(v.to_string());
        }
    }
    if flag("skipIntro", true) {
        out.title_args.push("-skipToIIS".into());
    }
    out
}

/// Formats like Rust's `f32` Display (the launcher's `bias.to_string()`).
fn format_f32(v: f32) -> String {
    v.to_string()
}

/// `key = value` from an ini text (last one wins; `;`/`#` comments dropped), lower case.
fn ini_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with([';', '#', '[']) {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            let v = v.split([';', '#']).next().unwrap_or("").trim();
            (k.trim().eq_ignore_ascii_case(key)).then(|| v.to_ascii_lowercase())
        })
        .last()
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
                "viper-vodka-{tag}-{}-{}",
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

    fn no_env(_: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn detects_vodka_by_name_sibling_launcher_or_build_id() {
        let t = Tmp::new("detect");
        let named = t.0.join("a").join("vodka.exe");
        touch(&named);
        assert!(is_vodka_runtime(&named));

        let beside = t.0.join("b").join("runtime.exe");
        touch(&beside);
        assert!(!is_vodka_runtime(&beside));
        touch(&t.0.join("b").join("vodka-launcher.exe"));
        assert!(is_vodka_runtime(&beside));

        let renamed = t.0.join("c").join("larp.exe");
        std::fs::create_dir_all(renamed.parent().unwrap()).unwrap();
        std::fs::write(&renamed, b"MZ....static VODKA-BUILD-ID:901ec6ca149c-20261211004937;...").unwrap();
        assert!(is_vodka_runtime(&renamed));

        let larp = t.0.join("d").join("larp.exe");
        std::fs::create_dir_all(larp.parent().unwrap()).unwrap();
        std::fs::write(&larp, b"MZ....LARP build").unwrap();
        assert!(!is_vodka_runtime(&larp));
    }

    #[test]
    fn launcher_base_prefers_portable_then_user_data_then_appdata() {
        let t = Tmp::new("base");
        let rt = t.0.join("GTA_6_vodka");
        let app = t.0.join("Roaming");
        std::fs::create_dir_all(&rt).unwrap();
        assert_eq!(launcher_base(&rt, None, Some(&app)), Some(app.join("app.skuza.vodka")));
        let ud = t.0.join("UserData");
        assert_eq!(launcher_base(&rt, Some(&ud), Some(&app)), Some(app.join("app.skuza.vodka")));
        std::fs::create_dir_all(&ud).unwrap();
        assert_eq!(launcher_base(&rt, Some(&ud), Some(&app)), Some(ud.join("larp-launcher")));
        touch(&rt.join("launcher-config.json"));
        assert_eq!(launcher_base(&rt, Some(&ud), Some(&app)), Some(rt.clone()));
    }

    #[test]
    fn defaults_match_the_launchers_first_start() {
        let t = Tmp::new("defaults");
        let rt = t.0.join("GTA_6_vodka");
        let base = t.0.join("app.skuza.vodka");
        touch(&rt.join("streamline").join("sl.interposer.dll"));
        touch(&rt.join("SDL3.dll"));
        touch(&rt.join("dlss").join("nvngx_dlss.dll"));
        touch(&rt.join("mfg").join("MFGUnlocker.dll"));
        std::fs::create_dir_all(rt.join("shader-replace")).unwrap();
        let p = plan(&rt, Some(&base), Some("{}"), &no_env);
        assert_eq!(p.run_flags, vec!["--console".to_string(), "series-s".into()]);
        assert_eq!(p.title_args, vec!["-skipToIIS".to_string()]);
        assert_eq!(p.get("LARP_DATA_DIR"), Some(&base.join("data").into_os_string()));
        assert_eq!(p.get("LARP_CACHE_DIR"), Some(&base.join("cache").into_os_string()));
        assert_eq!(p.get("LARP_STREAMLINE_DIR"), Some(&rt.join("streamline").into_os_string()));
        assert_eq!(p.get("LARP_SDL_PATH"), Some(&rt.clone().into_os_string()));
        assert_eq!(p.get("LARP_SHADER_REPLACE"), Some(&rt.join("shader-replace").into_os_string()));
        assert_eq!(p.get("LARP_DLSS_PATH"), Some(&rt.join("dlss").into_os_string()));
        assert_eq!(
            p.get("LARP_MFG_UNLOCKER"),
            Some(&rt.join("mfg").join("MFGUnlocker.dll").into_os_string())
        );
        assert_eq!(p.get("LARP_RT").unwrap(), "hardware");
        assert_eq!(p.get("LARP_SUBRENDER_WORKERS").unwrap(), "8");
        assert_eq!(p.get("LARP_LAZY_PIPELINES").unwrap(), "0");
        assert_eq!(p.get("LARP_ULTRAWIDE").unwrap(), "0");
        assert_eq!(p.get("LARP_DS_TRIGGER_STRENGTH").unwrap(), "strong");
        for absent in ["LARP_NO_TEARING", "LARP_VSYNC", "LARP_ASYNC_COMPUTE", "LARP_DS_TRIGGERS", "LARP_RESOLUTION", "LARP_OWNED"] {
            assert!(p.get(absent).is_none(), "{absent} set");
        }
    }

    #[test]
    fn reads_the_launchers_saved_config_and_settings() {
        let t = Tmp::new("config");
        let rt = t.0.join("GTA_6_vodka");
        let data = t.0.join("vodka-data");
        let game = t.0.join("game");
        touch(&rt.join("vodka.exe"));
        touch(&game.join("bindings.ini"));
        touch(&rt.join("streamline").join("sl.interposer.dll"));
        std::fs::create_dir_all(data.join("7952987A")).unwrap();
        std::fs::write(
            data.join("7952987A").join("settings.ini"),
            "; settings\nframe_generator = xess ; picked in F10\nframe_generation = 3x\n",
        )
        .unwrap();
        let config = serde_json::json!({
            "paths": {
                "gameDir": game,
                "dataDir": data,
                "cacheDir": t.0.join("c"),
                "bindings": "",
            },
            "launch": {
                "console": "series-x",
                "streamBudget": 4096,
                "skipIntro": false,
                "subrenderWorkers": 2,
                "allowTearing": false,
                "asyncCompute": false,
                "dsTriggers": false,
                "ultimateEdition": true,
                "viceCityPack": true,
                "resolution": "2560x1440",
                "mipBias": -0.5,
                "dsLightbar": "off",
            }
        })
        .to_string();
        let p = plan(&rt, Some(&t.0.join("base")), Some(&config), &no_env);
        assert_eq!(
            p.run_flags,
            vec!["--console".to_string(), "series-x".into(), "--stream-budget".into(), "4096".into()]
        );
        assert!(p.title_args.is_empty());
        assert_eq!(p.data_dir.as_deref(), Some(data.as_path()));
        assert_eq!(p.get("LARP_CACHE_DIR"), Some(&t.0.join("c").into_os_string()));
        assert_eq!(p.get("LARP_MNK_BINDINGS"), Some(&game.join("bindings.ini").into_os_string()));
        assert_eq!(p.get("LARP_XESS_FG").unwrap(), "3");
        assert!(p.get("LARP_MFG_UNLOCKER").is_none());
        assert_eq!(p.get("LARP_SUBRENDER_WORKERS").unwrap(), "5");
        assert_eq!(p.get("LARP_NO_TEARING").unwrap(), "1");
        assert_eq!(p.get("LARP_ASYNC_COMPUTE").unwrap(), "0");
        assert_eq!(p.get("LARP_DS_TRIGGERS").unwrap(), "0");
        assert_eq!(p.get("LARP_OWNED").unwrap(), "9PN4LLBR8RCH,9PLVSSH8849X");
        assert_eq!(p.get("LARP_RESOLUTION").unwrap(), "2560x1440");
        assert_eq!(p.get("LARP_MIP_BIAS").unwrap(), "-0.5");
        assert_eq!(p.get("LARP_DS_LIGHTBAR").unwrap(), "off");
    }

    #[test]
    fn without_a_launcher_config_the_runtime_keeps_its_own_data_folder() {
        let t = Tmp::new("noconfig");
        let rt = t.0.join("GTA_6_vodka");
        let base = t.0.join("app.skuza.vodka");
        std::fs::create_dir_all(&rt).unwrap();
        let p = plan(&rt, Some(&base), None, &no_env);
        assert!(p.get("LARP_DATA_DIR").is_none());
        assert!(p.get("LARP_CACHE_DIR").is_none());
        assert_eq!(p.run_flags, vec!["--console".to_string(), "series-s".into()]);
        // The launcher's data folder already holding the runtime's settings is used.
        touch(&base.join("data").join("7952987A").join("settings.ini"));
        let p = plan(&rt, Some(&base), None, &no_env);
        assert_eq!(p.get("LARP_DATA_DIR"), Some(&base.join("data").into_os_string()));
        // An outer LARP_DATA_DIR wins, as in the launcher.
        let outer = t.0.join("outer");
        let env = |k: &str| (k == "LARP_DATA_DIR").then(|| outer.clone().into_os_string());
        let p = plan(&rt, Some(&base), None, &env);
        assert_eq!(p.get("LARP_DATA_DIR"), Some(&outer.clone().into_os_string()));
    }

    #[test]
    fn ini_value_reads_last_key_without_comments() {
        let t = "[a]\nframe_generator = fsr\n# x = y\nFRAME_GENERATOR=XeSS ; c\n";
        assert_eq!(ini_value(t, "frame_generator").as_deref(), Some("xess"));
        assert_eq!(ini_value(t, "missing"), None);
    }
}
