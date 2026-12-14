//! One serialized queue owns the launcher state. Wine runs separately, so the
//! player can still edit settings or drop hot reload builds during play.
use super::{discover, keychain, resolve, runtime, WinMac};
use crate::{dev_account as dev, i18n, keybinds};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use viper_patch::{fetch, mods, rollback, store, update};

include!("../marketplace.rs");

struct Desktop<'a> {
    dir: &'a Path,
    wm: Option<WinMac>,
    game: Option<PathBuf>,
    child: Option<Child>,
    catalog: Vec<UiStoreMod>,
    installed: Vec<UiInstalledMod>,
    token: Option<String>,
    show_token: bool,
    account: Option<Value>,
    result: Value,
}

fn emit(value: Value) {
    println!("VIPER {value}");
}

fn open(path: &Path) -> Result<(), String> {
    Command::new("/usr/bin/open").arg(path).spawn().map(drop).map_err(|e| e.to_string())
}

impl Desktop<'_> {
    fn folder(&self) -> Result<&Path, String> {
        self.game
            .as_deref()
            .and_then(Path::parent)
            .ok_or_else(|| "Select your game first".into())
    }

    fn saves(&self) -> Option<PathBuf> {
        let wm = self.wm.as_ref()?;
        let manifest = fs::read_to_string(self.folder().ok()?.join("MicrosoftGame.config")).unwrap_or_default();
        let id = manifest
            .split_once("<TitleId>")
            .and_then(|(_, tail)| tail.split_once("</TitleId>"))
            .and_then(|(s, _)| u32::from_str_radix(s.trim(), 16).ok())
            .unwrap_or(0);
        Some(wm.data().join(format!("{id:08X}/saves")))
    }

    fn refresh(&mut self) {
        if let Ok(dir) = self.folder().map(Path::to_owned) {
            apply_channels(&mut self.catalog, &rollback::Prefs::load(&dir));
            mark_installed(&dir, &mut self.catalog);
            self.installed = scan_installed_mods(&dir, &self.catalog);
        }
    }

    fn state(&self, busy: bool, message: Option<&str>) {
        let mut state = json!({
            "version": env!("CARGO_PKG_VERSION"), "steps": [], "progress": 0,
            "choosing": !busy && self.child.is_none(), "failed": false, "status": message.unwrap_or(""),
            "winmac": self.wm.as_ref().map(|w| &w.root), "running": self.child.is_some(),
            "selectedRuntime": "winmac", "runtimes": [], "updateAvailable": null, "switchOffer": null,
            "betaEnabled": false, "betaVisible": false, "offlineMode": update::offline_mode(self.dir),
            "language": i18n::choice(), "detectedLanguage": i18n::detected().code, "gameLanguage": i18n::game_choice(),
            "gameDir": self.folder().ok(), "gameExe": self.game, "activeSavesPath": self.saves(),
            "customEnvVars": update::custom_env_vars(self.dir), "customLaunchArgs": update::custom_launch_args(self.dir),
            "favoriteMods": update::favorite_mods(self.dir),
            "betaModsDefault": self.folder().is_ok_and(|d| rollback::Prefs::load(d).beta_default),
            "storeMods": self.catalog, "installedMods": self.installed, "storeLoading": busy,
            "storeBusyId": null, "storeError": null, "toast": message,
            "devSignedIn": self.token.is_some(), "devAccount": self.account, "devBusy": busy,
            "devTokenShown": self.token.as_deref().filter(|_| self.show_token)
        });
        if let Some(fields) = self.result.as_object() {
            state.as_object_mut().unwrap().extend(fields.clone());
        }
        emit(json!({"state":state}));
    }

    fn select(&mut self, game: PathBuf) -> Result<(), String> {
        let dir = game.parent().ok_or("Missing game folder")?;
        mods::seed(dir)?;
        update::set_saved_game_exe(self.dir, &game)?;
        i18n::set_game_dir(dir);
        self.catalog.clear();
        self.game = Some(game);
        Ok(())
    }

    fn launch(&mut self, vanilla: bool) -> Result<(), String> {
        if self.child.is_some() {
            return Err("WinMac is running".into());
        }
        let wm = self.wm.as_ref().ok_or("Choose WinMac first")?;
        let game = self.game.as_ref().ok_or("Choose your game first")?;
        let _ = super::session(self.dir)?;
        let log = fs::File::create(self.dir.join("winmac.log")).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        cmd.arg("--runtime")
            .arg(&wm.root)
            .arg(game)
            .stdin(Stdio::null())
            .stdout(log.try_clone().map_err(|e| e.to_string())?)
            .stderr(log);
        if vanilla {
            cmd.arg("--no-mods");
        }
        self.child = Some(cmd.spawn().map_err(|e| e.to_string())?);
        Ok(())
    }

    fn catalog(&mut self) -> Result<(), String> {
        let dir = self.folder().ok();
        let replaced = dir.map(apply_store_replacements).unwrap_or_default();
        let mut catalog = fetch_store_mods(dir)?;
        if let Some(d) = dir {
            install_missing_successor_uis(d, &catalog, &replaced);
        }
        add_replaced_stubs(&mut catalog, &replaced);
        self.catalog = catalog;
        Ok(())
    }

    fn switches(&mut self, text: &str) -> Result<(), String> {
        for (key, _) in update::parse_custom_env_vars(text) {
            if !super::valid_switch(&key) {
                return Err(format!("Unsupported WinMac switch: {key}"));
            }
        }
        update::set_custom_env_vars(self.dir, text)?;
        if let Some(wm) = &self.wm {
            self.wm = Some(WinMac::new(&wm.root, self.dir)?);
        }
        Ok(())
    }

    fn handle(&mut self, request: Value) -> Result<String, String> {
        let kind = request["type"].as_str().unwrap_or_default();
        if self.child.is_some() && matches!(kind, "winmac_path" | "winmac_settings" | "game_path") {
            return Err("Close the game before changing installations".into());
        }
        if kind == "winmac_settings" {
            let settings = &request["settings"];
            if let Some(exe) = settings["exe"].as_str().filter(|s| !s.is_empty()) {
                self.select(resolve(Path::new(exe))?)?;
            }
            let mut vars: std::collections::BTreeMap<_, _> = update::parse_custom_env_vars(&update::custom_env_vars(self.dir))
                .into_iter()
                .collect();
            for group in ["values", "extra"] {
                for (key, value) in settings[group].as_object().into_iter().flatten() {
                    if let Some(v) = value.as_str().filter(|v| super::valid_switch(key) && !v.contains(['\n', '\r'])) {
                        vars.insert(key.clone(), v.to_owned());
                    }
                }
            }
            for (key, field) in [("WINMAC_TITLE_PROFILE", "profile"), ("WINMAC_GAME_DIR", "folder")] {
                if let Some(value) = settings[field].as_str().filter(|s| !s.is_empty() && !s.contains(['\n', '\r'])) {
                    vars.insert(key.to_owned(), value.to_owned());
                }
            }
            if vars.get("RAYS").is_some_and(|s| s == "1") {
                vars.insert("RAYS_PLUS".into(), "1".into());
            }
            self.switches(&vars.into_iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n"))?;
            return Ok("Imported WinMac settings".into());
        }
        if kind == "winmac_path" {
            let wm = WinMac::new(Path::new(request["path"].as_str().ok_or("Missing WinMac path")?), self.dir)?;
            fetch::write_atomic(&self.dir.join("winmac-path"), wm.root.as_os_str().as_encoded_bytes())?;
            self.wm = Some(wm);
            if self.game.is_none() {
                if let Some(game) = discover(self.dir, self.wm.as_ref()) {
                    self.select(game)?;
                }
            }
            return Ok("WinMac selected".into());
        }
        if update::offline_mode(self.dir)
            && (kind.starts_with("store_") && !matches!(kind, "store_remove" | "store_set_beta" | "store_set_beta_default")
                || matches!(
                    kind,
                    "dev_refresh" | "dev_sign_in" | "dev_edit" | "dev_withdraw" | "dev_dismiss_rejected" | "submit_suggestion"
                ))
        {
            return Err("Offline mode is enabled".into());
        }
        let action = serde_json::from_value::<IpcAction>(request.clone()).map_err(|e| e.to_string())?;
        use IpcAction::*;
        match action {
            Ready | ModsRefresh | AutoAssignKeybinds => {}
            GamePath { path } => self.select(resolve(&viper_patch::find::clean_input(&path))?)?,
            Play | QuickPlay => self.launch(false)?,
            NoMods => self.launch(true)?,
            ModsFolder => open(&mods::dir(self.folder()?))?,
            OpenLog => open(&self.dir.join("winmac.log"))?,
            OpenSavesFolder => {
                let path = self.saves().ok_or("Choose WinMac and the game first")?;
                fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                open(&path)?;
            }
            ImportSaves { source_path } => {
                if self.child.is_some() {
                    return Err("Quit the game before importing saves".into());
                }
                let path = self.saves().ok_or("Choose WinMac and the game first")?;
                let _session = super::session(self.dir)?;
                let summary = crate::saves::import_saves_from(Path::new(&source_path), &path)?;
                return Ok(format!("Imported {} save files", summary.files_copied));
            }
            SetCustomRuntime { env_vars, launch_args } => {
                self.switches(&env_vars)?;
                update::set_custom_launch_args(self.dir, &launch_args)?;
            }
            ToggleOffline { enabled } => update::set_offline_mode(self.dir, enabled)?,
            SetLanguage { code } => {
                i18n::choose(Some(self.dir), &code)?;
            }
            SetGameLanguage { code } => {
                i18n::choose_game(Some(self.dir), &code)?;
            }
            SetFavoriteMods { ids } => update::set_favorite_mods(self.dir, &ids)?,
            StoreRefresh => self.catalog()?,
            StoreSetBetaDefault { enabled } => rollback::set_beta_default(self.folder()?, enabled)?,
            StoreSetBeta { id, enabled } => rollback::set_beta(self.folder()?, &id, enabled)?,
            ModRollback { file, sha256 } => return rollback_mod(self.folder()?, &file, &sha256, &self.catalog),
            ModUnpin { file } if is_safe_mod_file(&file) => {
                rollback::unpin(self.folder()?, &file)?;
            }
            StoreInstall { id } => {
                let dir = self.folder()?;
                let cached = self.catalog.iter().find(|m| m.id == id);
                if let Some(m) = cached.filter(|m| is_safe_mod_file(&m.file)) {
                    rollback::unpin(dir, &m.file)?;
                }
                return Ok(install_store_mod(
                    &id,
                    cached,
                    || {
                        let v = store::install(dir, &id, |s| eprintln!("{s}"))?;
                        if let Some(m) = cached {
                            install_mod_ui(&mods::dir(dir), &m.file, m.ui_url.as_deref());
                        }
                        Ok(v)
                    },
                    || install_from_cloudflare(dir, &id, cached.cloned()),
                ));
            }
            StoreRemove { id } => {
                let m = self
                    .installed
                    .iter()
                    .find(|m| m.store_id.as_deref() == Some(id.as_str()))
                    .ok_or("Mod is not installed")?;
                return self.remove(m);
            }
            StoreMigrate { id } => return migrate_any(self.folder()?, &id, &self.catalog),
            StoreUpgradeAll => {
                self.catalog()?;
                let dir = self.folder()?;
                let signed = store::upgrade_all(dir, |s| eprintln!("{s}"));
                let prefs = rollback::Prefs::load(dir);
                for m in &self.catalog {
                    if m.installed.is_none() || prefs.pin(&m.file).is_some() {
                        continue;
                    }
                    if catalog_successor(&self.catalog, m).is_some() {
                        migrate_any(dir, &m.id, &self.catalog)?;
                    } else if m.compatible
                        && m.installed
                            .as_deref()
                            .is_some_and(|v| viper_patch::signed::wants_update(v, &m.version))
                    {
                        install_from_cloudflare(dir, &m.id, Some(m.clone()))?;
                    }
                }
                signed?;
                return Ok("Mods updated".into());
            }
            ModToggle { name, enabled } => {
                let m = self.installed(&name)?;
                if enabled != m.enabled {
                    let path = mods::dir(self.folder()?).join(&m.file);
                    let disabled = path.with_file_name(format!("{}.disabled", m.file));
                    let (src, dst) = if enabled { (disabled, path) } else { (path, disabled) };
                    if dst.exists() {
                        return Err(format!("{} already exists", dst.display()));
                    }
                    fs::rename(src, dst).map_err(|e| e.to_string())?;
                }
            }
            ModUninstall { name } => return self.remove(self.installed(&name)?),
            ModSaveConfig { name, config } => {
                self.installed(&name)?;
                fetch::write_atomic(&mods::dir(self.folder()?).join(format!("{name}.toml")), config.as_bytes())?;
                return Ok(tr!("native.mods.configSaved", file = format!("mods/{name}.toml")));
            }
            ModSetKeybind { name, action, binding } => {
                self.installed(&name)?;
                keybinds::set_mod_key_binding(&mods::dir(self.folder()?), &name, &action, &binding)?;
            }
            ModResetKeybind { name, action } => {
                self.installed(&name)?;
                keybinds::reset_mod_key_binding(&mods::dir(self.folder()?), &name, &action)?;
            }
            ModListFiles { req_id, .. } | ModReadFile { req_id, .. } | ModImportFile { req_id, .. } => {
                let reply = self.file_request(&request);
                let ok = reply.is_ok();
                emit(json!({"reply":[req_id, ok, reply.unwrap_or_else(Value::String)]}));
            }
            DevSignOut => {
                keychain::clear()?;
                self.account = None;
                self.token = None;
                self.show_token = false;
            }
            DevShowToken { show } => self.show_token = show,
            DevSignIn { token } => {
                let token = token.trim();
                if !dev::is_token(token) {
                    return Err(tr!("native.devAccount.notToken"));
                }
                let account = dev::call("GET", &format!("{}/me", dev::API), token, &[])?;
                keychain::save_token(token)?;
                self.account = Some(account);
                self.token = Some(token.into());
                self.show_token = false;
            }
            action @ SubmitSuggestion { .. } => {
                let result = submit_suggestion(action, self.token.clone())?;
                self.token = keychain::load()?;
                self.result = json!({"suggestionResult":result});
            }
            DevRefresh | DevEdit { .. } | DevWithdraw { .. } | DevDismissRejected { .. } => {
                let token = self.token.as_deref().ok_or("Sign in first")?;
                developer(action, token)?;
                self.account = Some(dev::call("GET", &format!("{}/me", dev::API), token, &[])?);
            }
            _ => return Err(format!("Unavailable on WinMac: {kind}")),
        }
        Ok(String::new())
    }

    fn installed(&self, name: &str) -> Result<&UiInstalledMod, String> {
        self.installed
            .iter()
            .find(|m| m.name == name && is_safe_mod_file(&m.file))
            .ok_or_else(|| "Unknown mod".into())
    }

    // Uninstall must also work when the network catalog isn't available.
    fn remove(&self, m: &UiInstalledMod) -> Result<String, String> {
        let dir = self.folder()?;
        let base = mods::dir(dir);
        if !is_safe_mod_file(&m.file) {
            return Err("Invalid mod file".into());
        }
        let file = if m.enabled {
            m.file.clone()
        } else {
            format!("{}.disabled", m.file)
        };
        fs::remove_file(base.join(file)).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(base.join(format!("{}.ui.html", m.name)));
        rollback::unpin(dir, &m.file)?;
        if let Some(id) = &m.store_id {
            let mut state = store::State::load(dir)?;
            if state.installed.remove(id).is_some() {
                state.save(dir)?;
            }
            let mut marketplace = MarketplaceState::load(&base);
            if let Some(old) = marketplace.installed.remove(id) {
                let unused: Vec<_> = old
                    .assets
                    .into_iter()
                    .filter(|a| !marketplace.installed.values().any(|other| other.assets.contains(a)))
                    .collect();
                remove_mod_assets(&base, &unused);
                marketplace.save(&base);
            }
        }
        Ok(tr!("native.mods.uninstalled", name = m.display_name))
    }

    fn file_request(&self, request: &Value) -> Result<Value, String> {
        let base = mods::dir(self.folder()?);
        let rel = request["path"]
            .as_str()
            .or_else(|| request["subdir"].as_str())
            .ok_or("Missing path")?;
        let path = safe_mods_subpath(&base, rel).ok_or("Invalid path")?;
        if base.is_symlink() || path.ancestors().take_while(|p| *p != base.as_path()).any(Path::is_symlink) {
            return Err("Invalid link".into());
        }
        match request["type"].as_str() {
            Some("mod_list_files") => {
                let mut names: Vec<_> = fs::read_dir(path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter(|e| e.path().is_file())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                Ok(json!(names))
            }
            Some("mod_read_file") => {
                if !path.is_file() || path.metadata().map_err(|e| e.to_string())?.len() > 24 << 20 {
                    return Err("File missing or too large".into());
                }
                Ok(json!(base64_encode(&fs::read(path).map_err(|e| e.to_string())?)))
            }
            _ => {
                let Some(source) = request["selected"].as_str() else {
                    return Ok(Value::Null);
                };
                let src = Path::new(source);
                let name = src.file_name().ok_or("Missing file name")?;
                if !src.extension().is_some_and(|s| s.eq_ignore_ascii_case("glb")) {
                    return Err("Select a GLB model".into());
                }
                fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                let dst = path.join(name);
                if dst.is_symlink() {
                    return Err("Invalid link".into());
                }
                fs::copy(src, dst).map_err(|e| e.to_string())?;
                Ok(json!(name.to_string_lossy()))
            }
        }
    }
}

fn developer(action: IpcAction, token: &str) -> Result<(), String> {
    use dev::Field::{File, Text};
    match action {
        IpcAction::DevEdit {
            id,
            name,
            description,
            author_name,
            source,
            closed_source,
            license,
            thumbnail_path,
        } => {
            let mut form = vec![
                Text("name", name),
                Text("description", description),
                Text("license", license),
                Text("source", if closed_source { String::new() } else { source }),
                Text("closedSource", closed_source.to_string()),
            ];
            if !author_name.is_empty() {
                form.push(Text("authorName", author_name));
            }
            if !thumbnail_path.is_empty() {
                form.push(File("thumbnail", thumbnail_path.into()));
            }
            dev::call("POST", &format!("{}/mods/{}", dev::API, dev::url_component(&id)), token, &form)?;
        }
        IpcAction::DevWithdraw { id } => {
            dev::call(
                "DELETE",
                &format!("{}/suggestions/{}", dev::API, dev::url_component(&id)),
                token,
                &[],
            )?;
        }
        IpcAction::DevDismissRejected { id } => {
            dev::call("DELETE", &format!("{}/rejected/{}", dev::API, dev::url_component(&id)), token, &[])?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn serve(dir: &Path) -> Result<i32, String> {
    let wm = runtime(dir).and_then(|p| WinMac::new(&p, dir).ok());
    let game = discover(dir, wm.as_ref());
    let mut app = Desktop {
        dir,
        wm,
        game: None,
        catalog: Vec::new(),
        installed: Vec::new(),
        child: None,
        token: None,
        show_token: false,
        account: None,
        result: Value::Null,
    };
    let mut initial = keychain::load().map(|token| app.token = token).err();
    if let Some(game) = game {
        if let Err(e) = app.select(game) {
            initial = Some(e);
        }
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    loop {
        if let Some(child) = app.child.as_mut() {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                app.child = None;
                app.refresh();
                app.state(
                    false,
                    Some(if status.success() {
                        "Game closed"
                    } else {
                        "WinMac stopped. Open the session log for details."
                    }),
                );
            }
        }
        let line = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(line) => line,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
        };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let kind = request["type"].as_str().unwrap_or_default().to_owned();
        app.result = Value::Null;
        if kind.starts_with("store_") || kind.starts_with("dev_") || kind == "submit_suggestion" {
            app.result = json!({"suggestionSubmitting":kind == "submit_suggestion", "storeBusyId":request["id"]});
            app.state(true, None);
            app.result = Value::Null;
        }
        let message = match app.handle(request) {
            Ok(msg) if msg.is_empty() => initial.take(),
            Ok(msg) => Some(msg),
            Err(err) => {
                if kind.starts_with("dev_") {
                    app.result = json!({"devError":err});
                }
                if kind == "submit_suggestion" {
                    app.result = json!({"suggestionError":err});
                }
                if kind == "store_refresh" {
                    app.result = json!({"storeError":err});
                }
                Some(err)
            }
        };
        if !kind.starts_with("mod_list") && !kind.starts_with("mod_read") && !kind.starts_with("mod_import") {
            app.refresh();
            app.state(false, message.as_deref());
        }
    }
    Ok(0)
}
