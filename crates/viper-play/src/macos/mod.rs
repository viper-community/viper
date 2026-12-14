//! Native host for WinMac. Only the game and its linked mods cross into Wine.
mod desktop;
pub(super) mod keychain;

use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use viper_patch::{easy, fetch, find, mods, update};

const SCRIPT: &str = "tools/macos/repro-native.sh";
const HELP: &str = "VIper for macOS (Apple Silicon)
  viper [GAME.exe|FOLDER] [--runtime WINMAC] [--offline] [--no-mods] [-- TITLE_ARGS...]
  viper patch [GAME.exe|FOLDER]
  viper mods | store ... [--dir GAME_FOLDER]
  viper --self-test-ui [seconds]   render the bundled launcher without starting WinMac

WINMAC is a configured WinMac folder, WinMac.app or repro-native.sh.
VIPER_WINMAC and WINMAC_GAME_EXE provide command-line defaults.
The desktop app remembers both choices. Rebuild the app to update VIper.";

fn support() -> Result<PathBuf, String> {
    let home = env::var_os("HOME").ok_or("HOME is unset")?;
    let dir = PathBuf::from(home).join("Library/Application Support/VIper");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

fn root(path: &Path) -> Result<PathBuf, String> {
    let p = path.canonicalize().map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = if p.ends_with(SCRIPT) {
        p.ancestors().nth(3).unwrap()
    } else if p.ends_with("WinMac.app") {
        p.parent().unwrap()
    } else {
        &p
    };
    if !dir.join(SCRIPT).is_file() || !dir.join("tools/macos/winmac.sh").is_file() {
        return Err(format!("Choose the WinMac folder containing {SCRIPT}"));
    }
    Ok(dir.to_owned())
}

fn runtime(dir: &Path) -> Option<PathBuf> {
    env::var_os("VIPER_WINMAC")
        .map(PathBuf::from)
        .or_else(|| fs::read_to_string(dir.join("winmac-path")).ok().map(PathBuf::from))
}

fn wine(path: &Path) -> String {
    format!("Z:{}", path.to_string_lossy().replace('/', "\\"))
}

fn local(path: &str, prefix: &Path) -> PathBuf {
    let p = path.replace('\\', "/");
    match p.split_once(":/") {
        Some(("z" | "Z", tail)) => Path::new("/").join(tail),
        Some((drive, tail)) if drive.len() == 1 => prefix.join("dosdevices").join(format!("{}:", drive.to_lowercase())).join(tail),
        _ => PathBuf::from(p),
    }
}

struct WinMac {
    root: PathBuf,
    prefix: PathBuf,
    paths: toml::Value,
    config: PathBuf,
    switches: std::collections::BTreeMap<String, String>,
}

impl WinMac {
    fn new(path: &Path, dir: &Path) -> Result<Self, String> {
        let switches: std::collections::BTreeMap<_, _> = update::parse_custom_env_vars(&update::custom_env_vars(dir))
            .into_iter()
            .filter(|(key, _)| valid_switch(key))
            .collect();
        let root = root(path)?;
        let prefix = switches
            .get("WINEPREFIX")
            .map(PathBuf::from)
            .or_else(|| env::var_os("WINEPREFIX").map(PathBuf::from))
            .unwrap_or_else(|| root.join("target/wineprefix-play"));
        let prefix = root.join(prefix);
        let config = switches
            .get("WINMAC_CONFIG")
            .cloned()
            .or_else(|| env::var("WINMAC_CONFIG").ok())
            .filter(|s| !s.is_empty())
            .map(|s| root.join(local(&s, &prefix)))
            .unwrap_or_else(|| root.join("winmac.toml"));
        let paths = if config.is_file() {
            let text = fs::read_to_string(&config).map_err(|e| e.to_string())?;
            let document: toml::Value = toml::from_str(&text).map_err(|e| format!("{}: {e}", config.display()))?;
            document
                .get("paths")
                .cloned()
                .unwrap_or_else(|| toml::Value::Table(Default::default()))
        } else {
            toml::Value::Table(Default::default())
        };
        Ok(Self {
            root,
            prefix,
            paths,
            config,
            switches,
        })
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        let name = format!("WINMAC_{}", key.to_ascii_uppercase());
        let value = self
            .switches
            .get(&name)
            .cloned()
            .or_else(|| env::var(name).ok())
            .or_else(|| self.paths.get(key)?.as_str().map(str::to_owned))?;
        if value.is_empty() || value == "0" {
            return None;
        }
        Some(self.root.join(local(&value, &self.prefix)))
    }

    fn data(&self) -> PathBuf {
        self.path("data_dir").unwrap_or_else(|| {
            self.prefix
                .join("drive_c/users")
                .join(env::var_os("USER").unwrap_or_default())
                .join("AppData/Local/winmac/data")
        })
    }

    fn configure(&self, cmd: &mut Command, game: &Path, image: &Path, dir: &Path) -> Result<(), String> {
        if !self.config.is_file() && (self.switches.contains_key("WINMAC_CONFIG") || env::var_os("WINMAC_CONFIG").is_some()) {
            return Err(format!("Missing configuration: {}", self.config.display()));
        }
        cmd.current_dir(&self.root)
            .arg(self.root.join(SCRIPT))
            .arg(image)
            .env("WINMAC_GAME_DIR", wine(game))
            .env("WINEPREFIX", &self.prefix);
        if self.config.is_file() {
            cmd.env("WINMAC_CONFIG", wine(&self.config));
        }
        if let Some(folder) = self.path("game_dir").filter(|p| game.starts_with(p)) {
            cmd.env("WINMAC_GAME_DIR", wine(&folder));
        }
        for key in ["cache_dir", "data_dir", "fidelityfx_dir"] {
            if let Some(path) = self.path(key) {
                cmd.env(format!("WINMAC_{}", key.to_ascii_uppercase()), wine(&path));
            }
        }
        if image.extension().is_some_and(|e| e == "viper") {
            // WinMac gates the balanced render-size override on the unmodified
            // executable's digest. Request its native size for a linked copy.
            if !self.switches.contains_key("WINMAC_UPSCALER_MODE") && env::var_os("WINMAC_UPSCALER_MODE").is_none() {
                cmd.env("WINMAC_UPSCALER_MODE", "quality");
            }
            self.profile(cmd, image, dir)?;
        }
        // WinMac builds from its checkout. Start Wine itself in the game folder so that
        // relative mod settings, assets, logs and hotreload/ all use the same root.
        let mut loader = env::var_os("WINE")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.root.join("target/wine-cx/bin/wine"));
        if !loader.is_file() && env::var_os("WINE").is_none() {
            loader = PathBuf::from(env::var_os("HOME").unwrap_or_default()).join("Library/Caches/winmac-macos/target/wine-cx/bin/wine");
        }
        let loader = std::path::absolute(loader).map_err(|e| e.to_string())?;
        if !loader.is_file() {
            return Err(format!("Missing {}. Finish WinMac setup first.", loader.display()));
        }
        let shim = dir.join("wine-launch");
        fs::create_dir_all(shim.join("bin")).map_err(|e| e.to_string())?;
        // winmac.sh resolves D3DMetal and the preloader relative to $WINE.
        for (target, link) in [
            (loader.parent().unwrap().join("../lib"), shim.join("lib")),
            (env::current_exe().map_err(|e| e.to_string())?, shim.join("bin/wine")),
        ] {
            if link.is_symlink() {
                fs::remove_file(&link).map_err(|e| e.to_string())?;
            }
            std::os::unix::fs::symlink(target, link).map_err(|e| e.to_string())?;
        }
        cmd.env("WINE", shim.join("bin/wine"))
            .env("VIPER_WINE", loader)
            .env("VIPER_WORKDIR", game);
        Ok(())
    }

    fn profile(&self, cmd: &mut Command, image: &Path, dir: &Path) -> Result<(), String> {
        let setting = self
            .switches
            .get("WINMAC_TITLE_PROFILE")
            .cloned()
            .or_else(|| env::var("WINMAC_TITLE_PROFILE").ok());
        if setting.is_some_and(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "0" | "off" | "none" | "false")) {
            return Ok(());
        }
        let mut sources: Vec<PathBuf> = match self.path("title_profile") {
            Some(path) => vec![path],
            None => fs::read_dir(self.data().join("profiles"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|s| s == "toml"))
                .collect(),
        };
        sources.sort();
        if sources.is_empty() {
            return Ok(());
        }
        let bytes = fs::read(image).map_err(|e| e.to_string())?;
        let size = viper_patch::pe::Pe::parse(&bytes).map_err(|e| e.to_string())?.size_of_image;
        let hash = blake3::hash(&bytes).to_hex().to_string();
        let mut adapted = None;
        for source in sources {
            let Ok(text) = fs::read_to_string(&source) else {
                continue;
            };
            let Ok(mut profile) = toml::from_str::<toml::Value>(&text) else {
                continue;
            };
            let Some(id) = profile.get_mut("image").and_then(toml::Value::as_table_mut) else {
                continue;
            };
            let Some(named) = id.get("blake3").and_then(toml::Value::as_str) else {
                continue;
            };
            if named.eq_ignore_ascii_case(&hash) {
                cmd.env("WINMAC_TITLE_PROFILE", source);
                return Ok(());
            }
            if !named.eq_ignore_ascii_case(crate::victory_patch::RETAIL_BUILD) || adapted.is_some() {
                continue;
            }
            id.insert("blake3".into(), toml::Value::String(hash.clone()));
            if id.contains_key("size_of_image") {
                id.insert("size_of_image".into(), toml::Value::Integer(size.into()));
            }
            adapted = Some(toml::to_string(&profile).map_err(|e| e.to_string())?);
        }
        let Some(text) = adapted else {
            return Ok(());
        };
        let path = dir.join("profiles").join(format!("{hash}.toml"));
        fetch::write_atomic(&path, text.as_bytes())?;
        cmd.env("WINMAC_TITLE_PROFILE", path);
        Ok(())
    }
}

fn valid_switch(key: &str) -> bool {
    matches!(key, "RAYS" | "RAYS_PLUS" | "WINEMSYNC" | "WINEPREFIX" | "WINEDEBUG")
        || key.starts_with("WINMAC_") && key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

fn resolve(input: &Path) -> Result<PathBuf, String> {
    let game = if input.is_file() && input.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
        find::validate_game(input)?;
        input.to_owned()
    } else {
        find::resolve_game(input, &[])?.0
    };
    game.canonicalize().map_err(|e| e.to_string())
}

fn discover(dir: &Path, wm: Option<&WinMac>) -> Option<PathBuf> {
    let path = env::var_os("WINMAC_GAME_EXE").map(PathBuf::from);
    if let Some(p) = path {
        return resolve(&p).ok();
    }
    update::saved_game_exe(dir)
        .filter(|p| find::validate_game(p).is_ok())
        .or_else(|| resolve(&wm?.path("game_dir")?).ok())
        .or_else(find::find_local)
}

fn session(dir: &Path) -> Result<fs::File, String> {
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("session.lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "A VIper session is already running")?;
    Ok(lock)
}

fn play(dir: &Path, wm: &WinMac, game: &Path, no_mods: bool, offline: bool, args: &[OsString]) -> Result<i32, String> {
    let folder = game.parent().ok_or("Game has no parent folder")?;
    if game.starts_with(&wm.root) {
        return Err("WinMac requires the game outside its checkout".into());
    }
    let _session = session(dir)?;
    let image = if no_mods {
        game.to_owned()
    } else {
        crate::i18n::set_game_dir(folder);
        mods::seed(folder)?;
        if !offline && update::enabled_in(folder) {
            desktop::apply_store_replacements(folder);
            if let Err(e) = viper_patch::store::upgrade_all(folder, |s| eprintln!("{s}")) {
                eprintln!("Store update: {e}");
            }
        }
        crate::keybinds::ensure_auto_assigned_menu_keys(&mods::dir(folder));
        if mods::scan(folder)?.is_empty() && mods::hot_files(folder).is_none() {
            game.to_owned()
        } else {
            easy::ensure_patched(game)?
        }
    };
    let mut cmd = Command::new("/bin/bash");
    cmd.envs(&wm.switches);
    wm.configure(&mut cmd, folder, &image, dir)?;
    let custom = update::parse_custom_launch_args(&update::custom_launch_args(dir));
    if !custom.is_empty() || !args.is_empty() {
        cmd.arg("--").args(custom).args(args);
    }
    eprintln!("WinMac: {}", image.display());
    let status = cmd.status();
    let _ = fs::remove_file(dir.join("wine-launch/bin/wine"));
    let _ = fs::remove_file(dir.join("wine-launch/lib"));
    let status = status.map_err(|e| format!("Cannot start WinMac: {e}"))?;
    Ok(status.code().unwrap_or(1))
}

pub(super) fn entry() -> Option<i32> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if env::args_os().next().is_some_and(|p| Path::new(&p).ends_with("wine")) {
        let (Some(loader), Some(cwd)) = (env::var_os("VIPER_WINE"), env::var_os("VIPER_WORKDIR")) else {
            eprintln!("Missing the WinMac launch environment");
            return Some(1);
        };
        let err = Command::new(&loader)
            .args(args)
            .current_dir(cwd)
            .env("WINE", loader)
            .env_remove("VIPER_WINE")
            .env_remove("VIPER_WORKDIR")
            .exec();
        eprintln!("Cannot start Wine: {err}");
        return Some(1);
    }
    match args.first().and_then(|a| a.to_str()) {
        Some("--license" | "--self-test") => return None,
        Some(crate::SELF_TEST_UI_ARG) => {
            // Use the actual app host and page, without starting the desktop backend.
            let err = match env::current_exe() {
                Ok(exe) => Command::new(exe.with_file_name("VIperLauncher")).args(&args).exec(),
                Err(e) => e,
            };
            eprintln!("self-test-ui requires the packaged VIper.app: {err}");
            return Some(1);
        }
        Some("-h" | "--help") => {
            println!("{HELP}\n{}", viper_patch::cli::HELP.lines().take(7).collect::<Vec<_>>().join("\n"));
            return Some(0);
        }
        Some("update" | "rollback") => {
            eprintln!("Replace VIper.app with the desired Mac build. Use store upgrade for mods.");
            return Some(2);
        }
        _ => {}
    }
    Some(match support().and_then(|dir| run(&dir, args)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("VIper: {e}");
            1
        }
    })
}

fn run(dir: &Path, args: Vec<OsString>) -> Result<i32, String> {
    crate::i18n::init(dir);
    let first = args.first().and_then(|s| s.to_str());
    if first == Some("--desktop") {
        return desktop::serve(dir);
    }
    let mut path = runtime(dir);
    let mut offline = update::offline_mode(dir);
    let mut no_mods = false;
    let patch = first == Some("patch");
    let mut input = None;
    let mut it = args.iter().skip(usize::from(patch));
    let cli = matches!(first, Some("mods" | "store"));
    if cli && args.iter().any(|s| s == "--dir") {
        return Ok(viper_patch::cli::dispatch(&env::args().skip(1).collect::<Vec<_>>()).unwrap_or(2));
    }
    if !cli {
        while let Some(a) = it.next() {
            match a.to_str() {
                Some("--") => break,
                Some("--runtime") => path = Some(PathBuf::from(it.next().ok_or("--runtime needs a WinMac folder")?)),
                Some("--offline") => offline = true,
                Some("--no-mods") => no_mods = true,
                Some(s) if s.starts_with('-') => return Err(format!("Unknown option {s}")),
                _ if input.is_some() => return Err("Choose one game executable".into()),
                _ => input = Some(PathBuf::from(a)),
            }
        }
    }
    let wm = match path.as_deref().map(|p| WinMac::new(p, dir)).transpose() {
        Err(_) if patch || cli => None,
        other => other?,
    };
    let game = match input {
        Some(p) => resolve(&p)?,
        None => discover(dir, wm.as_ref()).ok_or("Choose your game executable or folder")?,
    };
    if cli {
        let mut text: Vec<_> = env::args().skip(1).collect();
        text.extend(["--dir".into(), game.parent().unwrap().display().to_string()]);
        return Ok(viper_patch::cli::dispatch(&text).unwrap_or(2));
    }
    if patch {
        let _session = session(dir)?;
        println!("{}", easy::ensure_patched(&game)?.display());
        return Ok(0);
    }
    play(
        dir,
        &wm.ok_or("Select WinMac with --runtime or VIPER_WINMAC")?,
        &game,
        no_mods,
        offline,
        &it.cloned().collect::<Vec<_>>(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_round_trip_with_spaces_and_unicode() {
        let path = Path::new("/Volumes/Games & Mods/Été/game.viper");
        assert_eq!(local(&wine(path), Path::new("/prefix")), path);
        assert_eq!(
            local(r"c:\users\player", Path::new("/prefix")),
            Path::new("/prefix/dosdevices/c:/users/player")
        );
        assert_eq!(local("Z:/games/title.exe", Path::new("/prefix")), Path::new("/games/title.exe"));
    }

    #[test]
    fn launcher_switches_are_scoped_to_winmac() {
        for key in ["WINMAC_CONSOLE", "WINMAC_METALFX_FG", "RAYS", "WINEPREFIX"] {
            assert!(valid_switch(key));
        }
        for key in ["PATH", "HOME", "BASH_ENV", "VIPER_WORKDIR", "WINMAC_BAD=VALUE"] {
            assert!(!valid_switch(key));
        }
    }

    #[test]
    fn finder_and_script_refer_to_the_same_checkout() {
        let dir = env::temp_dir().join(format!("viper-winmac-{}", std::process::id()));
        let app = dir.join("WinMac.app");
        fs::create_dir_all(&app).unwrap();
        fs::create_dir_all(dir.join("tools/macos")).unwrap();
        fs::write(dir.join(SCRIPT), "").unwrap();
        assert!(root(&app).is_err());
        fs::write(dir.join("tools/macos/winmac.sh"), "").unwrap();
        let expected = dir.canonicalize().unwrap();
        for path in [app, dir.clone(), dir.join(SCRIPT)] {
            assert_eq!(root(&path).unwrap(), expected);
        }
        let lock = session(&dir).unwrap();
        assert!(session(&dir).is_err());
        drop(lock);
        assert!(session(&dir).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }
}
