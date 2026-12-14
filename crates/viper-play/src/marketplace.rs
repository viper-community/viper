// Shared by the WebView2 and WKWebView hosts. Keep the IPC schema and mod storage identical.

/// Default Mod Marketplace catalog URL (fallback if signed store-v1.toml is unavailable).
const MARKETPLACE_JSON_URL: &str = "https://viper-mods.com/mods.json";
/// Mod Suggestions upload endpoint (uploads under "Suggestion" tag, hidden from users).
const SUGGESTIONS_URL: &str = "https://viper-mods.com/suggestions";

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiAuthor {
    name: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    socials: std::collections::BTreeMap<String, String>,
}

impl<'de> Deserialize<'de> for UiAuthor {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum RawAuthor {
            Name(String),
            Obj {
                name: String,
                #[serde(default)]
                socials: std::collections::BTreeMap<String, String>,
            },
        }
        match RawAuthor::deserialize(deserializer)? {
            RawAuthor::Name(name) => Ok(UiAuthor {
                name,
                socials: std::collections::BTreeMap::new(),
            }),
            RawAuthor::Obj { name, socials } => Ok(UiAuthor { name, socials }),
        }
    }
}

/// An extra file a marketplace mod ships (3D models, textures), installed under `mods/`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UiStoreAsset {
    /// Path relative to the mods folder, e.g. `models/duck.glb`.
    path: String,
    url: String,
    sha256: String,
    size: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UiStoreMod {
    id: String,
    name: String,
    version: String,
    author: UiAuthor,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    authors: Vec<UiAuthor>,
    description: String,
    file: String,
    size: u64,
    #[serde(default)]
    url: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    ui_url: Option<String>,
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    closed_source: bool,
    #[serde(default)]
    license: String,
    #[serde(default)]
    min_viper_version: Option<String>,
    /// Downloads so far (the marketplace counts them; the catalog comes most downloaded first).
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    assets: Vec<UiStoreAsset>,
    #[serde(default)]
    installed: Option<String>,
    #[serde(default = "default_true")]
    compatible: bool,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    maintenance_notes: Option<String>,
    #[serde(default)]
    warning: Option<String>,
    /// The id of the catalog mod that replaces this one. Superseded mods are hidden from the
    /// marketplace; an installed one is offered a migration to its successor.
    #[serde(default)]
    superseded_by: Option<String>,
    /// A stand-in for a mod the signed store index lists as replaced (`[[replaced]]`): migrating
    /// it goes through `viper_patch::store::migrate`, which only touches the store's own builds.
    #[serde(skip)]
    from_index: bool,
    /// A newer test build for players who opted into beta versions of this mod (`beta` in
    /// mods.json, `beta = { ... }` in the signed index). Launchers before it ignore the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    beta: Option<UiBuild>,
    /// The stable build, kept while the beta one stands in for it ([`apply_channels`]).
    #[serde(skip)]
    stable: Option<UiBuild>,
    /// The beta build stands in: version, url, sha256 and size are the beta's.
    #[serde(default)]
    on_beta: bool,
}

fn default_true() -> bool {
    true
}

/// One build of a store mod: the stable release or the beta ([`UiStoreMod::beta`]).
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UiBuild {
    version: String,
    url: String,
    sha256: String,
    size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ui_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_viper_version: Option<String>,
}

impl UiStoreMod {
    /// The version of its stable release (the catalog's, also while the beta stands in).
    fn stable_version(&self) -> &str {
        self.stable.as_ref().map_or(&self.version, |b| &b.version)
    }

    /// Its beta build, when one newer than the stable release is listed.
    fn live_beta(&self) -> Option<&UiBuild> {
        self.beta.as_ref().filter(|b| {
            viper_patch::signed::is_newer(&b.version, self.stable_version())
                && !b.url.is_empty()
                && b.sha256.len() == 64
                && b.size > 0
        })
    }
}

/// Puts each catalog mod on its update channel (`viper_patch::rollback::Prefs`): for a mod the
/// player gets beta versions of, a newer beta build stands in for the stable release (its version,
/// download, hash and size; its page and minimum VIper when it has its own), so everything after
/// this (installed versions, update badges, Update, Update all) works on that build. Stable
/// players never see the beta's version. Can run again on the same list (a changed choice).
fn apply_channels(mods: &mut [UiStoreMod], prefs: &viper_patch::rollback::Prefs) {
    for m in mods.iter_mut() {
        if let Some(st) = m.stable.take() {
            m.version = st.version;
            m.url = st.url;
            m.sha256 = st.sha256;
            m.size = st.size;
            m.ui_url = st.ui_url;
            m.min_viper_version = st.min_viper_version;
        }
        m.on_beta = false;
        if !prefs.wants_beta(&m.id) || m.superseded_by.is_some() {
            continue;
        }
        let Some(b) = m.live_beta().cloned() else { continue };
        m.stable = Some(UiBuild {
            version: std::mem::replace(&mut m.version, b.version),
            url: std::mem::replace(&mut m.url, b.url),
            sha256: std::mem::replace(&mut m.sha256, b.sha256),
            size: std::mem::replace(&mut m.size, b.size),
            ui_url: m.ui_url.clone(),
            min_viper_version: m.min_viper_version.clone(),
        });
        if b.ui_url.is_some() {
            m.ui_url = b.ui_url;
        }
        if b.min_viper_version.is_some() {
            m.min_viper_version = b.min_viper_version;
        }
        m.on_beta = true;
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiInstalledMod {
    name: String,
    display_name: String,
    file: String,
    size: u64,
    enabled: bool,
    store_id: Option<String>,
    store_version: Option<String>,
    latest_version: Option<String>,
    has_update: bool,
    /// Set when the catalog says this mod was replaced by another one (`supersededBy`).
    replaced_by: Option<UiReplacement>,
    /// Not a VIper mod at all (a LARP mod, an ASI host): the patcher leaves it out of the game.
    native: bool,
    config_text: String,
    custom_ui_html: Option<String>,
    /// The version the player rolled back to: no updates until they unpin it or pick Update.
    pinned: Option<String>,
    /// Kept earlier builds it can roll back to (newest first; not the one installed).
    rollback: Vec<UiBackup>,
    /// The player gets beta versions of this mod.
    beta_opt_in: bool,
    /// The store's beta version, when one newer than the stable release is listed.
    beta_version: Option<String>,
    /// Kept builds of mods the store merged into this one (their DLL is gone): they can be put back.
    retired: Vec<UiRetired>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiBackup {
    version: String,
    sha256: String,
    /// Milliseconds since 1970.
    saved: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiRetired {
    file: String,
    name: String,
    version: String,
    sha256: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UiReplacement {
    id: String,
    name: String,
    version: String,
}

#[cfg_attr(target_os = "macos", allow(dead_code))] // Windows-only runtime controls share this schema.
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum IpcAction {
    Ready,
    Play,
    QuickPlay,
    ClearShaders,
    BakeShaders,
    UpdateAndPlay,
    UpdateOnly,
    NoMods,
    ModsFolder,
    ToggleBeta { enabled: bool },
    ToggleConsole { enabled: bool },
    ToggleOffline { enabled: bool },
    SetLanguage { code: String },
    SetGameLanguage { code: String },
    TogglePerformance { enabled: bool },
    SetPreloadJobs { jobs: u32 },
    SetCustomRuntime { env_vars: String, launch_args: String },
    SetShareSaves { enabled: bool },
    OpenSavesFolder,
    ScanSaves,
    ImportSaves { source_path: String },
    BrowseImportSaves,
    RestoreSettings,
    SelectRuntime { id: Option<String> },
    FetchRuntimeReleases { runtime: String },
    AddRuntime { kind: String, name: String, value: String },
    RemoveRuntime { id: String },
    SetFavoriteMods { ids: Vec<String> },
    BrowseVictory,
    PickFile { target: String },
    PickGameExe,
    /// The folder picker, for the game's folder.
    PickGameFolder,
    /// A path the player pasted or typed: the game exe, its folder, or a file in it.
    GamePath { path: String },
    Switch,
    OpenLog,
    Close,
    OpenUrl { url: String },
    StoreRefresh,
    StoreInstall { id: String },
    StoreRemove { id: String },
    /// Replace an installed superseded mod with its successor.
    StoreMigrate { id: String },
    StoreUpgradeAll,
    /// Put back a kept build of an installed mod (`file`) and pin it.
    ModRollback { file: String, sha256: String },
    /// Let a rolled-back mod update again.
    ModUnpin { file: String },
    /// Beta versions of store mod `id` on or off.
    StoreSetBeta { id: String, enabled: bool },
    /// Beta versions for every mod without its own choice.
    StoreSetBetaDefault { enabled: bool },
    ModsRefresh,
    ModToggle { name: String, enabled: bool },
    ModUninstall { name: String },
    ModSaveConfig { name: String, config: String },
    ModSetKeybind { name: String, action: String, binding: String },
    ModResetKeybind { name: String, action: String },
    AutoAssignKeybinds,
    ModListFiles { req_id: String, subdir: String },
    ModReadFile { req_id: String, path: String },
    ModImportFile { req_id: String, subdir: String },
    SubmitSuggestion {
        name: String,
        version: String,
        description: String,
        author_name: String,
        /// Private contact for moderators (required by the server; may be omitted only for a
        /// new version of a mod that already has one on file).
        #[serde(default)]
        discord_username: String,
        #[serde(default)]
        author_github: String,
        #[serde(default)]
        author_discord: String,
        #[serde(default)]
        author_x: String,
        #[serde(default)]
        author_website: String,
        #[serde(default)]
        video_url: String,
        #[serde(default)]
        source: String,
        #[serde(default)]
        closed_source: bool,
        dll_path: String,
        #[serde(default)]
        ui_path: String,
        #[serde(default)]
        thumbnail_path: String,
        /// A new version of this live mod (My Mods); empty for a new mod.
        #[serde(default)]
        updates_mod_id: String,
    },
    DevRefresh,
    DevSignIn { token: String },
    DevSignOut,
    DevShowToken { show: bool },
    DevEdit {
        id: String,
        name: String,
        description: String,
        #[serde(default)]
        author_name: String,
        #[serde(default)]
        source: String,
        #[serde(default)]
        closed_source: bool,
        #[serde(default)]
        license: String,
        #[serde(default)]
        thumbnail_path: String,
    },
    DevWithdraw { id: String },
    DevDismissRejected { id: String },
}

const MARKETPLACE_STATE_FILE: &str = ".viper-marketplace.json";

#[derive(Clone, Default, Serialize, Deserialize)]
struct MarketplaceRecord {
    file: String,
    name: String,
    version: String,
    sha256: String,
    /// Asset files installed with the mod (paths relative to the mods folder).
    #[serde(default)]
    assets: Vec<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct MarketplaceState {
    #[serde(default)]
    installed: std::collections::BTreeMap<String, MarketplaceRecord>,
}

impl MarketplaceState {
    fn load(mods_dir: &Path) -> Self {
        std::fs::read_to_string(mods_dir.join(MARKETPLACE_STATE_FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }
    fn save(&self, mods_dir: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = viper_patch::fetch::write_atomic(&mods_dir.join(MARKETPLACE_STATE_FILE), text.as_bytes());
        }
    }
}

fn file_sha256_hex(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| viper_patch::signed::sha256_hex(&b))
}

/// The version of the copy of DLL `file` the player uses, as this launcher's records know it (by
/// its SHA-256: the marketplace record, the signed store's, VIper's own built-in copy), else "".
/// Labels a build kept for rollback.
fn installed_version_label(game_dir: &Path, file: &str) -> String {
    let Some(sha) = viper_patch::rollback::player_copy(game_dir, file).and_then(|p| file_sha256_hex(&p)) else {
        return String::new();
    };
    let mods_dir = viper_patch::mods::dir(game_dir);
    MarketplaceState::load(&mods_dir)
        .installed
        .values()
        // A record without a hash (older launchers wrote none) still names its file's version.
        .find(|r| r.file.eq_ignore_ascii_case(file) && (r.sha256.eq_ignore_ascii_case(&sha) || r.sha256.is_empty()))
        .map(|r| r.version.clone())
        .or_else(|| {
            viper_patch::store::State::load(game_dir).ok().and_then(|st| {
                st.installed
                    .values()
                    .find(|i| i.file.eq_ignore_ascii_case(file) && i.sha256.eq_ignore_ascii_case(&sha))
                    .map(|i| i.version.clone())
            })
        })
        .or_else(|| viper_patch::mods::built_in_version(game_dir, file))
        .unwrap_or_default()
}

/// Rolls DLL `file` back to its kept build `sha256` (`viper_patch::rollback::restore`: checked
/// against its recorded SHA-256, the current build kept, settings untouched, pinned) and brings
/// this launcher's marketplace record along. A build of a mod the store merged into another one
/// comes back as that mod again, and the mod that took it over is turned off so the two don't
/// fight over the same game state. Returns the message for the player.
fn rollback_mod(game_dir: &Path, file: &str, sha256: &str, catalog: &[UiStoreMod]) -> Result<String, String> {
    if !is_safe_mod_file(file) {
        return Err(tr!("native.mods.invalidFileName", file = file));
    }
    let current = installed_version_label(game_dir, file);
    let b = viper_patch::rollback::restore(game_dir, file, sha256, &current)?;
    let mods_dir = viper_patch::mods::dir(game_dir);
    let mut st = MarketplaceState::load(&mods_dir);
    let id = st
        .installed
        .iter()
        .find(|(_, r)| r.file.eq_ignore_ascii_case(file))
        .map(|(id, _)| id.clone())
        .or_else(|| (!b.id.is_empty()).then(|| b.id.clone()));
    let name = catalog
        .iter()
        .find(|m| m.file.eq_ignore_ascii_case(file))
        .map(|m| m.name.clone())
        .unwrap_or_else(|| default_display_name(mod_stem(file)));
    if let Some(id) = id {
        let rec = st.installed.entry(id).or_insert_with(|| MarketplaceRecord {
            file: file.to_string(),
            name: name.clone(),
            version: String::new(),
            sha256: String::new(),
            assets: Vec::new(),
        });
        rec.version = b.version.clone();
        rec.sha256 = b.sha256.clone();
        st.save(&mods_dir);
    }
    let mut turned_off = None;
    if !b.replaced_by.is_empty() {
        if let Some(succ) = catalog.iter().find(|m| m.id == b.replaced_by && is_safe_mod_file(&m.file)) {
            let on = mods_dir.join(&succ.file);
            if on.is_file() && std::fs::rename(&on, mods_dir.join(format!("{}.disabled", succ.file))).is_ok() {
                turned_off = Some(succ.name.clone());
            }
        }
    }
    Ok(match turned_off {
        Some(successor) => tr!("native.mods.rolledBackSuccessorOff", name = name, version = b.version, successor = successor),
        None => tr!("native.mods.rolledBack", name = name, version = b.version),
    })
}

/// `message` (a whole translated sentence about the failed file operation), with the advice for a
/// folder Windows won't let VIper write to when that's why it failed.
fn io_failed(message: String, err: &std::io::Error) -> String {
    if viper_patch::fetch::is_permission_denied(err) {
        tr!("native.io.permissionDenied", message = message)
    } else {
        message
    }
}

fn default_display_name(stem: &str) -> String {
    if stem.eq_ignore_ascii_case("viper_trainer") {
        "Default Mod".to_string()
    } else if stem.eq_ignore_ascii_case("viper_model_replacement") {
        "Model Swapper".to_string()
    } else {
        stem.to_string()
    }
}

fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title>")? + "<title>".len();
    let end = start + lower[start..].find("</title>")?;
    let title = decode_html_entities(html[start..end].trim());
    if title.is_empty() || title.len() > 64 {
        None
    } else {
        Some(title)
    }
}

/// Decodes the character references a page `<title>` uses (`&amp;`, `&lt;`, `&#39;`, `&#x2019;`,
/// ...), so "Keyboard &amp; Mouse Settings" reads "Keyboard & Mouse Settings". Unknown ones stay.
fn decode_html_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let decoded = rest.find(';').filter(|&j| j <= 10).and_then(|j| {
            let name = &rest[1..j];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, j))
        });
        match decoded {
            Some((c, j)) => {
                out.push(c);
                rest = &rest[j + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn safe_mods_subpath(mods_dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = mods_dir.to_path_buf();
    for seg in rel.replace('\\', "/").split('/') {
        let seg = seg.trim();
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains(':') || seg.contains('\0') {
            return None;
        }
        out.push(seg);
    }
    Some(out)
}

fn base64_encode(bytes: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TAB[((n >> 18) & 63) as usize] as char);
        out.push(TAB[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TAB[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TAB[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Scans `game_dir/mods` for enabled (`.dll`) and disabled (`.dll.disabled`) mods, their TOML
/// configs, version info against the Marketplace catalog, and optional custom UI HTML.
fn scan_installed_mods(game_dir: &Path, store_mods: &[UiStoreMod]) -> Vec<UiInstalledMod> {
    let mods_dir = viper_patch::mods::dir(game_dir);
    let _ = crate::keybinds::ensure_auto_assigned_menu_keys(&mods_dir);
    let store_state = viper_patch::store::State::load(game_dir).unwrap_or_default();
    let mp_state = MarketplaceState::load(&mods_dir);
    let prefs = viper_patch::rollback::Prefs::load(game_dir);
    let kept = viper_patch::rollback::list_all(game_dir);
    let Ok(entries) = std::fs::read_dir(&mods_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let lower = file_name.to_ascii_lowercase();
        let (enabled, dll_name) = if lower.ends_with(".dll") {
            (true, file_name.clone())
        } else if let Some(stripped) = lower.strip_suffix(".disabled") {
            if !stripped.ends_with(".dll") {
                continue;
            }
            let dll_name = file_name[..file_name.len() - ".disabled".len()].to_string();
            // `x.dll` and `x.dll.disabled` side by side: one mod, the enabled copy wins (the next
            // update removes the stale one). Listing both showed the mod twice under one name.
            if mods_dir.join(&dll_name).is_file() {
                continue;
            }
            (false, dll_name)
        } else {
            continue;
        };
        let stem = dll_name
            .strip_suffix(".dll")
            .or_else(|| dll_name.strip_suffix(".DLL"))
            .unwrap_or(&dll_name)
            .to_string();
        let size = entry.metadata().map_or(0, |m| m.len());
        let native = std::fs::read(&path).is_ok_and(|b| viper_patch::native::is_native_dll(&b));
        let config_text = std::fs::read_to_string(mods_dir.join(format!("{stem}.toml"))).unwrap_or_default();
        let custom_ui_html = std::fs::read_to_string(mods_dir.join(format!("{stem}.ui.html")))
            .or_else(|_| std::fs::read_to_string(mods_dir.join(&stem).join("ui.html")))
            .ok();
        let mp_match = mp_state
            .installed
            .iter()
            .find(|(_, r)| r.file.eq_ignore_ascii_case(&dll_name));
        let store_match = store_state
            .installed
            .iter()
            .find(|(_, i)| i.file.eq_ignore_ascii_case(&dll_name));
        // VIper's own K&M copy is not the store's K&M fork, which shares the file name (see
        // `fetch_store_mods`): unless the fork was installed, don't pair the two.
        let builtin_kbm = dll_name.eq_ignore_ascii_case(viper_patch::mods::BUILT_IN_KBM_FILE)
            && mp_match.is_none()
            && store_match.is_none()
            && viper_patch::mods::built_in_version(game_dir, &dll_name).is_some();
        let catalog_match = store_mods
            .iter()
            .find(|m| m.file.eq_ignore_ascii_case(&dll_name))
            .filter(|m| !builtin_kbm || m.installed.is_some());

        let store_id = catalog_match
            .map(|m| m.id.clone())
            .or_else(|| mp_match.map(|(id, _)| id.clone()))
            .or_else(|| store_match.map(|(id, _)| id.clone()));
        let display_name = catalog_match
            .map(|m| m.name.clone())
            .or_else(|| mp_match.map(|(_, r)| r.name.clone()).filter(|n| !n.is_empty()))
            .or_else(|| custom_ui_html.as_deref().and_then(extract_html_title))
            .unwrap_or_else(|| default_display_name(&stem));
        let latest_version = catalog_match.map(|m| m.version.clone());
        let installed_version = catalog_match
            .and_then(|m| m.installed.clone())
            .or_else(|| mp_match.map(|(_, r)| r.version.clone()))
            .or_else(|| store_match.map(|(_, i)| i.version.clone()))
            .or_else(|| builtin_kbm.then(|| viper_patch::mods::built_in_version(game_dir, &dll_name)).flatten());
        let replaced_by = catalog_match.and_then(|c| catalog_successor(store_mods, c)).map(|n| UiReplacement {
            id: n.id.clone(),
            name: n.name.clone(),
            version: n.version.clone(),
        });
        let pinned = prefs.pin(&dll_name).map(|p| p.version.clone());
        // Rolled back: no update offered until the player unpins it or picks Update.
        let has_update = pinned.is_none()
            && (replaced_by.is_some()
                || match (catalog_match, installed_version.as_deref()) {
                    (Some(c), Some(inst)) => viper_patch::signed::wants_update(inst, &c.version) && c.compatible,
                    _ => false,
                });
        let latest_version = replaced_by.as_ref().map(|r| r.version.clone()).or(latest_version);
        let current_sha = file_sha256_hex(&path);
        let rollback = kept
            .iter()
            .filter(|b| b.file.eq_ignore_ascii_case(&dll_name))
            .filter(|b| !current_sha.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&b.sha256)))
            .map(|b| UiBackup {
                version: b.version.clone(),
                sha256: b.sha256.clone(),
                saved: b.saved,
            })
            .collect();
        let beta_opt_in = store_id.as_deref().is_some_and(|id| prefs.wants_beta(id));
        let beta_version = catalog_match.and_then(|c| c.live_beta()).map(|b| b.version.clone());
        let retired = store_id
            .as_deref()
            .map(|id| {
                kept.iter()
                    .filter(|b| b.replaced_by == id && viper_patch::rollback::player_copy(game_dir, &b.file).is_none())
                    .map(|b| UiRetired {
                        file: b.file.clone(),
                        name: store_mods
                            .iter()
                            .find(|m| m.file.eq_ignore_ascii_case(&b.file))
                            .map(|m| m.name.clone())
                            .unwrap_or_else(|| default_display_name(mod_stem(&b.file))),
                        version: b.version.clone(),
                        sha256: b.sha256.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        out.push(UiInstalledMod {
            name: stem,
            display_name,
            file: dll_name,
            size,
            enabled,
            store_id,
            store_version: installed_version,
            latest_version,
            has_update,
            replaced_by,
            native,
            config_text,
            custom_ui_html,
            pinned,
            rollback,
            beta_opt_in,
            beta_version,
            retired,
        });
    }
    out.sort_by(|a, b| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()));
    out
}

fn mod_stem(file: &str) -> &str {
    file.strip_suffix(".dll")
        .or_else(|| file.strip_suffix(".DLL"))
        .unwrap_or(file)
}

fn is_safe_mod_file(file: &str) -> bool {
    !file.is_empty()
        && !file.contains('/')
        && !file.contains('\\')
        && !file.contains("..")
        && file.to_ascii_lowercase().ends_with(".dll")
}

/// Asset types a marketplace mod may ship next to its DLL (never code).
const ASSET_EXTS: &[&str] = &["glb", "tex", "png", "jpg", "jpeg", "json", "txt", "bin"];
/// Largest single asset accepted.
const MAX_ASSET: u64 = 64 << 20;

fn asset_path_ok(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    !rel.trim().is_empty()
        && !rel.starts_with('/')
        && !rel.starts_with('\\')
        && !rel.contains("..")
        && !rel.contains(':')
        && lower.rsplit_once('.').is_some_and(|(_, ext)| ASSET_EXTS.contains(&ext))
}

/// Downloads `m`'s assets into `mods_dir` (skipping files already there with the right SHA-256).
/// Returns their relative paths.
fn install_mod_assets(mods_dir: &Path, m: &UiStoreMod) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    for a in &m.assets {
        if !asset_path_ok(&a.path) || a.url.is_empty() || a.sha256.is_empty() || a.size > MAX_ASSET {
            return Err(tr!("native.mods.invalidAsset", name = m.name, path = a.path));
        }
        let dest = safe_mods_subpath(mods_dir, &a.path).ok_or_else(|| tr!("native.mods.invalidAssetPath", path = a.path))?;
        let have = file_sha256_hex(&dest).is_some_and(|h| h.eq_ignore_ascii_case(&a.sha256));
        if !have {
            let data = get_mod_file(&a.url, &a.path, a.size, &a.sha256)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| io_failed(tr!("native.io.cannotCreate", path = parent.display(), error = e), &e))?;
            }
            viper_patch::fetch::write_atomic(&dest, &data)?;
        }
        done.push(a.path.clone());
    }
    Ok(done)
}

/// Removes asset files recorded for a marketplace mod.
fn remove_mod_assets(mods_dir: &Path, assets: &[String]) {
    for rel in assets {
        if asset_path_ok(rel) {
            if let Some(p) = safe_mods_subpath(mods_dir, rel) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// Removes a previous marketplace DLL (and its UI) when a mod's file name changed between versions.
fn remove_renamed_mod_file(mods_dir: &Path, old_file: &str, new_file: &str) {
    if old_file.eq_ignore_ascii_case(new_file) || !is_safe_mod_file(old_file) {
        return;
    }
    let _ = std::fs::remove_file(mods_dir.join(old_file));
    let _ = std::fs::remove_file(mods_dir.join(format!("{old_file}.disabled")));
    let _ = std::fs::remove_file(mods_dir.join(format!("{}.ui.html", mod_stem(old_file))));
}

/// Writes a store mod's DLL over the copy the player uses: the enabled `file` when there is one,
/// else a disabled `file.disabled`, which stays disabled. A second copy under the other name is an
/// older install and is removed. Returns the path written.
fn place_mod_file(mods_dir: &Path, file: &str, data: &[u8]) -> Result<PathBuf, String> {
    let on = mods_dir.join(file);
    let off = mods_dir.join(format!("{file}.disabled"));
    let (dest, other) = if !on.exists() && off.exists() { (off, on) } else { (on, off) };
    viper_patch::fetch::write_atomic(&dest, data)?;
    if other.exists() {
        let _ = std::fs::remove_file(&other);
    }
    Ok(dest)
}

/// Install / Update of store mod `id`: the signed store index first (`store`), else the
/// marketplace catalog (`marketplace`). The index comes from a mirror that can lag the catalog
/// (it once still listed a mod's previous version for hours), so when the index's version is
/// older than the catalog's `cached` one the catalog build is installed as well: an Update click
/// ends on the version the launcher compares against, and its badge clears.
fn install_store_mod(
    id: &str,
    cached: Option<&UiStoreMod>,
    store: impl FnOnce() -> Result<String, String>,
    marketplace: impl FnOnce() -> Result<String, String>,
) -> String {
    match store() {
        Ok(v) => match cached.filter(|c| {
            !c.url.is_empty() && !c.sha256.is_empty() && viper_patch::signed::wants_update(&v, &c.version)
        }) {
            Some(_) => match marketplace() {
                Ok(msg) => msg,
                Err(e) => tr!("native.store.installedPartial", id = id, version = v, failedVersion = cached.map_or("", |c| c.version.as_str()), error = e),
            },
            None => tr!("native.store.installedId", id = id),
        },
        Err(store_err) => match marketplace() {
            Ok(msg) => msg,
            Err(cf_err) => tr!("native.store.installFailed", error = cf_err, storeError = store_err),
        },
    }
}

/// Downloads a mod file (DLL or asset, `name`) that must be `size` bytes with SHA-256 `sha256`:
/// from `url`, or from its mirrors when `url`'s host can't be reached (see `viper_patch::mirror`).
fn get_mod_file(url: &str, name: &str, size: u64, sha256: &str) -> Result<Vec<u8>, String> {
    let mirrors = viper_patch::mirror::mod_file_mirrors(name, sha256);
    viper_patch::mirror::first_of(url, &mirrors, viper_patch::mirror::falls_back, |u| {
        viper_patch::fetch::get_checked(u, size, sha256)
    })
}

/// The marketplace catalog (`mods.json`). When viper-mods.com can't be reached (some internet
/// providers reset the TLS handshake with it), the mods come from the signed store index on its
/// mirrors instead ([`catalog_from_index`]).
fn fetch_cloudflare_catalog() -> Result<Vec<UiStoreMod>, String> {
    #[derive(Deserialize)]
    struct CfCatalog {
        #[serde(default)]
        mods: Vec<UiStoreMod>,
    }
    let bytes = match viper_patch::fetch::get(MARKETPLACE_JSON_URL, 1 << 20) {
        Ok(b) => b,
        Err(e) if viper_patch::mirror::falls_back(&e) => {
            return match viper_patch::store::fetch_published_index_unrecorded() {
                Ok(index) => {
                    eprintln!("VIper: {}; showing the store from the signed index on the mirrors", viper_patch::mirror::explain(MARKETPLACE_JSON_URL, e));
                    Ok(catalog_from_index(&index))
                }
                Err(index_err) => Err(tr!(
                    "native.store.catalogAndIndexFailed",
                    error = viper_patch::mirror::explain(MARKETPLACE_JSON_URL, e),
                    indexError = index_err
                )),
            };
        }
        Err(e) => return Err(e),
    };
    let catalog: CfCatalog =
        serde_json::from_slice(&bytes).map_err(|e| tr!("native.store.badCatalog", error = e))?;
    Ok(catalog.mods)
}

/// The catalog as the signed store index gives it (no thumbnails, tags, assets or download
/// counts, which only `mods.json` has). Mods built for another VIper ABI are marked incompatible.
fn catalog_from_index(index: &viper_patch::signed::StoreIndex) -> Vec<UiStoreMod> {
    index
        .mods
        .iter()
        .filter(|m| !index.revoked.iter().any(|r| r.sha256.eq_ignore_ascii_case(&m.sha256)))
        .filter_map(|m| {
            let v = serde_json::json!({
                "id": m.id, "name": m.name, "version": m.version, "author": {"name": m.author},
                "description": m.description, "file": m.file, "size": m.size, "url": m.url,
                "sha256": m.sha256, "source": m.source, "license": m.license,
                "compatible": viper_patch::store::runs_here(m),
                "beta": m.beta.as_ref().filter(|b| b.abi.is_none_or(|a| a == m.abi)).map(|b| serde_json::json!({
                    "version": b.version, "url": b.url, "sha256": b.sha256, "size": b.size,
                })),
            });
            serde_json::from_value::<UiStoreMod>(v).ok()
        })
        .collect()
}

fn install_mod_ui(mods_dir: &Path, file: &str, ui_url: Option<&str>) {
    let Some(url) = ui_url.map(str::trim).filter(|u| !u.is_empty()) else {
        return;
    };
    match viper_patch::fetch::get(url, 1 << 20) {
        Ok(bytes) => {
            let ui_dest = mods_dir.join(format!("{}.ui.html", mod_stem(file)));
            if let Err(e) = viper_patch::fetch::write_atomic(&ui_dest, &bytes) {
                eprintln!("VIper: could not write {}: {e}", ui_dest.display());
            }
        }
        Err(e) => {
            eprintln!("VIper: could not download UI from {url}: {e}");
        }
    }
}

fn install_from_cloudflare(game_dir: &Path, id: &str, cached: Option<UiStoreMod>) -> Result<String, String> {
    let from_cache = cached
        .as_ref()
        .is_some_and(|m| !m.url.is_empty() && !m.sha256.is_empty());
    let mut m = match cached {
        Some(m) if !m.url.is_empty() && !m.sha256.is_empty() => m,
        _ => fetch_cloudflare_catalog()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| tr!("native.store.noSuchMod", id = id))?,
    };
    let validate_mod = |m: &UiStoreMod| -> Result<(), String> {
        if !is_safe_mod_file(&m.file) {
            return Err(tr!("native.mods.invalidFileName", file = m.file));
        }
        if let Some(min_v) = m.min_viper_version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if viper_patch::signed::is_newer(min_v, env!("CARGO_PKG_VERSION")) {
                return Err(tr!(
                    "native.store.needsNewerViper",
                    name = m.name,
                    minVersion = min_v,
                    version = env!("CARGO_PKG_VERSION")
                ));
            }
        }
        if m.url.is_empty() || m.sha256.is_empty() {
            return Err(tr!("native.store.missingDownload", id = id));
        }
        Ok(())
    };
    validate_mod(&m)?;
    let data = match get_mod_file(&m.url, &m.file, m.size, &m.sha256) {
        Ok(d) => d,
        Err(first_err) if from_cache => {
            // The mod may have been updated in-place on the marketplace after the launcher cached
            // mods.json; refresh the catalog once and retry with the latest hash/URL.
            if let Ok(fresh) = fetch_cloudflare_catalog().and_then(|list| {
                list.into_iter()
                    .find(|x| x.id == id)
                    .ok_or_else(|| tr!("native.store.noSuchMod", id = id))
            }) {
                if fresh.url != m.url || fresh.size != m.size || !fresh.sha256.eq_ignore_ascii_case(&m.sha256) {
                    validate_mod(&fresh)?;
                    m = fresh;
                    get_mod_file(&m.url, &m.file, m.size, &m.sha256)?
                } else {
                    return Err(first_err);
                }
            } else {
                return Err(first_err);
            }
        }
        Err(e) => return Err(e),
    };
    let mods_dir = viper_patch::mods::dir(game_dir);
    // Assets first: the DLL only goes in once everything it needs is there.
    let assets = install_mod_assets(&mods_dir, &m)?;
    let prev = installed_version_label(game_dir, &m.file);
    viper_patch::rollback::keep_before_replace(
        game_dir,
        &m.file,
        &m.sha256,
        viper_patch::rollback::Label { version: &prev, id: &m.id, replaced_by: "" },
        |l| eprintln!("{l}"),
    );
    place_mod_file(&mods_dir, &m.file, &data)?;
    install_mod_ui(&mods_dir, &m.file, m.ui_url.as_deref());
    let mut mp_state = MarketplaceState::load(&mods_dir);
    if let Some(prev) = mp_state.installed.get(&m.id) {
        remove_renamed_mod_file(&mods_dir, &prev.file, &m.file);
        let stale: Vec<String> = prev.assets.iter().filter(|a| !assets.contains(a)).cloned().collect();
        remove_mod_assets(&mods_dir, &stale);
    }
    mp_state.installed.insert(
        m.id.clone(),
        MarketplaceRecord {
            file: m.file.clone(),
            name: m.name.clone(),
            version: m.version.clone(),
            sha256: m.sha256.clone(),
            assets,
        },
    );
    mp_state.save(&mods_dir);
    Ok(tr!("native.store.installed", name = m.name, version = m.version))
}

#[cfg(windows)]
fn remove_from_cloudflare(game_dir: &Path, id: &str, cached: Option<UiStoreMod>) -> Result<String, String> {
    let m = match cached {
        Some(m) if !m.file.is_empty() => m,
        _ => fetch_cloudflare_catalog()?
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| tr!("native.store.noSuchMod", id = id))?,
    };
    if !is_safe_mod_file(&m.file) {
        return Err(tr!("native.mods.invalidFileName", file = m.file));
    }
    let mods_dir = viper_patch::mods::dir(game_dir);
    let active = mods_dir.join(&m.file);
    let disabled = mods_dir.join(format!("{}.disabled", m.file));
    let mut removed = false;
    for p in [&active, &disabled] {
        match std::fs::remove_file(p) {
            Ok(()) => removed = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_failed(tr!("native.io.cannotDelete", path = p.display(), error = e), &e)),
        }
    }
    let ui_path = mods_dir.join(format!("{}.ui.html", mod_stem(&m.file)));
    let _ = std::fs::remove_file(&ui_path);
    let mut mp_state = MarketplaceState::load(&mods_dir);
    if let Some(rec) = mp_state.installed.remove(id) {
        remove_mod_assets(&mods_dir, &rec.assets);
    }
    mp_state.save(&mods_dir);
    if !removed {
        return Err(tr!("native.store.notInstalled", id = id));
    }
    Ok(tr!("native.store.removed", name = m.name))
}

/// `(id, sha256)` of every mod this launcher's marketplace records say it installed: those copies
/// count as the store's when the store replaces a mod.
fn marketplace_installs(game_dir: &Path) -> Vec<(String, String)> {
    MarketplaceState::load(&viper_patch::mods::dir(game_dir))
        .installed
        .into_iter()
        .map(|(id, r)| (id, r.sha256))
        .collect()
}

/// Swaps installed mods the signed store index lists as replaced for the mods that took them over
/// (`viper_patch::store::check_replaced`: installs the replacement, keeps on/off state and hotkeys,
/// removes the old store DLL, never a user's own build), then drops this launcher's records of the
/// ones swapped. Returns the index's replaced list (empty when it can't be read: nothing changes,
/// and it is tried again next time). The player is told through `viper_patch::store::take_notices`.
pub(crate) fn apply_store_replacements(game_dir: &Path) -> Vec<viper_patch::signed::Replaced> {
    let also = marketplace_installs(game_dir);
    match viper_patch::store::check_replaced(game_dir, &also, |l| println!("{l}")) {
        Ok(list) => {
            forget_replaced_records(game_dir, &list);
            list
        }
        Err(e) => {
            eprintln!("VIper: replaced mods not checked: {e}");
            Vec::new()
        }
    }
}

/// Drops the marketplace records (and assets no other mod uses) of replaced mods that are gone.
fn forget_replaced_records(game_dir: &Path, list: &[viper_patch::signed::Replaced]) {
    let mods_dir = viper_patch::mods::dir(game_dir);
    let mut st = MarketplaceState::load(&mods_dir);
    let mut changed = false;
    for r in list {
        if mods_dir.join(&r.file).exists() || mods_dir.join(format!("{}.disabled", r.file)).exists() {
            continue;
        }
        if let Some(rec) = st.installed.remove(&r.id) {
            let keep: Vec<String> = st.installed.values().flat_map(|x| x.assets.clone()).collect();
            let stale: Vec<String> = rec.assets.into_iter().filter(|a| !keep.contains(a)).collect();
            remove_mod_assets(&mods_dir, &stale);
            changed = true;
        }
    }
    if changed {
        st.save(&mods_dir);
    }
}

/// Puts in the settings page of a replacement the store installed (the signed index carries no
/// page), when the catalog has one and it isn't there yet.
fn install_missing_successor_uis(game_dir: &Path, catalog: &[UiStoreMod], list: &[viper_patch::signed::Replaced]) {
    let mods_dir = viper_patch::mods::dir(game_dir);
    for r in list {
        let Some(m) = catalog.iter().find(|m| m.id == r.replaced_by) else { continue };
        let installed = mods_dir.join(&m.file).is_file() || mods_dir.join(format!("{}.disabled", m.file)).is_file();
        if installed && !mods_dir.join(format!("{}.ui.html", mod_stem(&m.file))).exists() {
            install_mod_ui(&mods_dir, &m.file, m.ui_url.as_deref());
        }
    }
}

/// Adds a hidden stand-in catalog entry for every replaced mod the catalog no longer lists, so a
/// copy left in place (a user's own build, or a replacement that couldn't be installed yet) shows
/// "Replaced by ..." in the installed list.
fn add_replaced_stubs(catalog: &mut Vec<UiStoreMod>, list: &[viper_patch::signed::Replaced]) {
    for r in list {
        if catalog.iter().any(|m| m.id == r.id || m.file.eq_ignore_ascii_case(&r.file)) {
            continue;
        }
        let v = serde_json::json!({
            "id": r.id, "name": if r.name.trim().is_empty() { &r.id } else { &r.name },
            "version": "", "author": {"name": ""}, "description": r.reason, "file": r.file, "size": 0,
            "supersededBy": r.replaced_by,
        });
        if let Ok(mut m) = serde_json::from_value::<UiStoreMod>(v) {
            m.from_index = true;
            catalog.push(m);
        }
    }
}

/// Migrates catalog mod `id` to its successor: through the signed store for a mod the index lists
/// as replaced, else the catalog's `supersededBy` path.
fn migrate_any(game_dir: &Path, id: &str, catalog: &[UiStoreMod]) -> Result<String, String> {
    let Some(stub) = catalog.iter().find(|m| m.id == id && m.from_index) else {
        return migrate_from_cloudflare(game_dir, id, catalog);
    };
    let msg = viper_patch::store::migrate(game_dir, id, &marketplace_installs(game_dir), |l| println!("{l}"))?;
    let done = [viper_patch::signed::Replaced {
        id: stub.id.clone(),
        name: stub.name.clone(),
        file: stub.file.clone(),
        replaced_by: stub.superseded_by.clone().unwrap_or_default(),
        sha256s: Vec::new(),
        reason: String::new(),
        keys: Default::default(),
    }];
    forget_replaced_records(game_dir, &done);
    install_missing_successor_uis(game_dir, catalog, &done);
    Ok(msg)
}

/// The catalog entry that replaces `m` (its `supersededBy`), if the catalog has it.
fn catalog_successor<'a>(catalog: &'a [UiStoreMod], m: &UiStoreMod) -> Option<&'a UiStoreMod> {
    let id = m.superseded_by.as_deref().map(str::trim).filter(|id| !id.is_empty() && *id != m.id)?;
    catalog.iter().find(|x| x.id == id && x.superseded_by.is_none())
}

/// The folder a mod keeps its own files in (`mods/<package>/`, see `viper::storage`): the Cargo
/// package name, which is the DLL stem with `_` back to `-`.
fn mod_package_dir(mods_dir: &Path, file: &str) -> PathBuf {
    mods_dir.join(mod_stem(file).replace('_', "-"))
}

/// Copies `from` to `to` unless `to` already exists (or `from` doesn't).
fn copy_if_absent(from: &Path, to: &Path) -> Result<bool, String> {
    if to.exists() || !from.is_file() {
        return Ok(false);
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io_failed(tr!("native.io.cannotCreate", path = parent.display(), error = e), &e))?;
    }
    std::fs::copy(from, to).map_err(|e| io_failed(tr!("native.io.cannotCopy", path = from.display(), error = e), &e))?;
    Ok(true)
}

/// Moves an installed mod `old` to the mod that supersedes it, `new`.
///
/// If `new` is not installed yet: the old mod's settings (`mods/<old_stem>.toml` and its saved
/// `mods/<old-package>/settings.toml`) are copied to the new mod's names where it has none, then
/// `install` puts the new mod in, and it is disabled again if the old one was disabled. Then the
/// old DLL, its UI, its assets (those the new mod doesn't also use) and its marketplace record
/// are removed. The old settings files stay where they are.
fn migrate_superseded(
    game_dir: &Path,
    old: &UiStoreMod,
    new: &UiStoreMod,
    install: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    if !is_safe_mod_file(&old.file) {
        return Err(tr!("native.mods.invalidFileName", file = old.file));
    }
    if !is_safe_mod_file(&new.file) {
        return Err(tr!("native.mods.invalidFileName", file = new.file));
    }
    if old.file.eq_ignore_ascii_case(&new.file) {
        return Err(tr!("native.store.sameFile", old = old.name, new = new.name));
    }
    let mods_dir = viper_patch::mods::dir(game_dir);
    let old_active = mods_dir.join(&old.file);
    let old_disabled = mods_dir.join(format!("{}.disabled", old.file));
    let old_was_disabled = !old_active.is_file() && old_disabled.is_file();
    let new_active = mods_dir.join(&new.file);
    let new_installed = new_active.is_file() || mods_dir.join(format!("{}.disabled", new.file)).is_file();

    // Hotkeys the new mod doesn't bind yet come along under the same action names (never
    // overwriting one it has), also when it was already installed.
    let carry_keys = || {
        if let Err(e) = viper_patch::store::carry_keys(
            &mods_dir.join(format!("{}.toml", mod_stem(&old.file))),
            &mods_dir.join(format!("{}.toml", mod_stem(&new.file))),
            &Default::default(),
        ) {
            eprintln!("VIper: {e}");
        }
    };
    let msg = if new_installed {
        carry_keys();
        tr!("native.store.removedAlreadyInstalled", old = old.name, new = new.name)
    } else {
        copy_if_absent(
            &mods_dir.join(format!("{}.toml", mod_stem(&old.file))),
            &mods_dir.join(format!("{}.toml", mod_stem(&new.file))),
        )?;
        copy_if_absent(
            &mod_package_dir(&mods_dir, &old.file).join("settings.toml"),
            &mod_package_dir(&mods_dir, &new.file).join("settings.toml"),
        )?;
        install()?;
        carry_keys();
        if old_was_disabled && new_active.is_file() {
            let disabled = mods_dir.join(format!("{}.disabled", new.file));
            std::fs::rename(&new_active, &disabled)
                .map_err(|e| io_failed(tr!("native.io.cannotDisable", path = new_active.display(), error = e), &e))?;
        }
        tr!("native.store.replaced", old = old.name, new = new.name, version = new.version)
    };

    // Kept for rollback (Roll back on the new mod's page puts it back).
    let old_version = installed_version_label(game_dir, &old.file);
    if let Err(e) = viper_patch::rollback::keep(
        game_dir,
        &old.file,
        viper_patch::rollback::Label { version: &old_version, id: &old.id, replaced_by: &new.id },
    ) {
        eprintln!("VIper: could not keep {} for rollback: {e}", old.name);
    }
    let _ = viper_patch::rollback::unpin(game_dir, &old.file);
    for p in [&old_active, &old_disabled] {
        match std::fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_failed(tr!("native.io.cannotDelete", path = p.display(), error = e), &e)),
        }
    }
    let _ = std::fs::remove_file(mods_dir.join(format!("{}.ui.html", mod_stem(&old.file))));
    let mut mp_state = MarketplaceState::load(&mods_dir);
    let keep: Vec<String> = mp_state.installed.get(&new.id).map(|r| r.assets.clone()).unwrap_or_default();
    if let Some(rec) = mp_state.installed.remove(&old.id) {
        let stale: Vec<String> = rec.assets.into_iter().filter(|a| !keep.contains(a)).collect();
        remove_mod_assets(&mods_dir, &stale);
    }
    mp_state.installed.retain(|_, r| !r.file.eq_ignore_ascii_case(&old.file));
    mp_state.save(&mods_dir);
    // A record in the older signed store, if the mod came from there.
    let _ = viper_patch::store::remove(game_dir, &old.id);
    Ok(msg)
}

/// [`migrate_superseded`] for the catalog mod `old_id`, installing its successor from the marketplace.
fn migrate_from_cloudflare(game_dir: &Path, old_id: &str, catalog: &[UiStoreMod]) -> Result<String, String> {
    let old = catalog
        .iter()
        .find(|m| m.id == old_id)
        .ok_or_else(|| tr!("native.store.noSuchMod", id = old_id))?;
    let new = catalog_successor(catalog, old)
        .ok_or_else(|| tr!("native.store.noReplacement", name = old.name))?;
    migrate_superseded(game_dir, old, new, || install_from_cloudflare(game_dir, &new.id, Some(new.clone())))
}

/// Fetches the Mod Marketplace catalog directly from the Marketplace JSON endpoint
/// (tracking per-mod versions & SHA-256 against `game_dir/mods` when `game_dir` is known).
fn fetch_store_mods(game_dir: Option<&Path>) -> Result<Vec<UiStoreMod>, String> {
    let mut mods = fetch_cloudflare_catalog()?;
    let Some(game_dir) = game_dir else {
        for m in &mut mods {
            if let Some(min_v) = m.min_viper_version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if viper_patch::signed::is_newer(min_v, env!("CARGO_PKG_VERSION")) {
                    m.compatible = false;
                }
            }
        }
        return Ok(mods);
    };
    apply_channels(&mut mods, &viper_patch::rollback::Prefs::load(game_dir));
    mark_installed(game_dir, &mut mods);
    Ok(mods)
}

/// Works out, from the mods folder as it is now, which version of each catalog mod is installed
/// (`installed`) and whether this launcher can run it (`compatible`). Cheap (no network): run again
/// whenever the folder may have changed (Play seeding a built-in, Refresh, a new window) so a
/// cached catalog never shows a stale installed version.
fn mark_installed(game_dir: &Path, mods: &mut [UiStoreMod]) {
    let mods_dir = viper_patch::mods::dir(game_dir);
    let mp_state = MarketplaceState::load(&mods_dir);
    for m in mods.iter_mut() {
        m.installed = None;
        if let Some(min_v) = m.min_viper_version.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if viper_patch::signed::is_newer(min_v, env!("CARGO_PKG_VERSION")) {
                m.compatible = false;
            }
        }
        let active = mods_dir.join(&m.file);
        let disabled = mods_dir.join(format!("{}.disabled", m.file));
        let disk_path = if active.is_file() {
            Some(active)
        } else if disabled.is_file() {
            Some(disabled)
        } else {
            None
        };
        if let Some(p) = disk_path {
            let disk_sha = file_sha256_hex(&p);
            let same_hash = disk_sha
                .as_deref()
                .is_some_and(|h| !m.sha256.is_empty() && h.eq_ignore_ascii_case(&m.sha256));
            if same_hash {
                m.installed = Some(m.version.clone());
            } else if m.file.eq_ignore_ascii_case(viper_patch::mods::BUILT_IN_KBM_FILE)
                && !mp_state.installed.get(&m.id).is_some_and(|r| {
                    disk_sha.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&r.sha256))
                })
                && viper_patch::mods::built_in_version(game_dir, &m.file).is_some()
            {
                // The store's `viper_kbm.dll` is a separate fork that shares the file name. VIper's
                // own K&M copy is not an installed copy of it, so it is not offered as its update.
                m.installed = None;
            } else if let Some(v) = viper_patch::mods::built_in_version(game_dir, &m.file).filter(|v| {
                // Same version from this file's own Marketplace record: republished in place, so
                // fall through to `-old` below. Otherwise it is VIper's own (bundled) copy.
                let from_record = mp_state.installed.get(&m.id).is_some_and(|r| {
                    disk_sha.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&r.sha256))
                });
                *v != m.version || !from_record
            }) {
                // VIper's own copy of a built-in mod (e.g. the trainer bundled with this launcher).
                m.installed = Some(v);
            } else if let Some(rec) = mp_state.installed.get(&m.id) {
                if rec.version != m.version {
                    m.installed = Some(rec.version.clone());
                } else {
                    m.installed = Some(format!("{}-old", rec.version));
                }
            } else {
                m.installed = Some("outdated".to_string());
            }
        }
    }
}

/// Both launcher hosts submit the same multipart form.
fn submit_suggestion(action: IpcAction, dev_token: Option<String>) -> Result<String, String> {
    let IpcAction::SubmitSuggestion {
        name,
        version,
        description,
        author_name,
        discord_username,
        author_github,
        author_discord,
        author_x,
        author_website,
        video_url,
        source,
        closed_source,
        dll_path,
        ui_path,
        thumbnail_path,
        updates_mod_id,
    } = action else {
        return Err("expected a mod submission".into());
    };
    let dll = PathBuf::from(dll_path.trim());
    if !dll.is_file() {
        return Err(tr!("native.dev.dllNotFound", path = dll.display()));
    }
    let mut socials = std::collections::BTreeMap::new();
    if !author_github.trim().is_empty() {
        socials.insert("github", author_github.trim());
    }
    if !author_discord.trim().is_empty() {
        socials.insert("discord", author_discord.trim());
    }
    if !author_x.trim().is_empty() {
        socials.insert("x", author_x.trim());
    }
    if !author_website.trim().is_empty() {
        socials.insert("website", author_website.trim());
    }
    let socials_json = serde_json::to_string(&socials).unwrap_or_else(|_| "{}".into());
    use crate::dev_account::Field;
    let mut form = vec![
        Field::Text("name", name.trim().into()),
        Field::Text("version", version.trim().into()),
        Field::Text("description", description.trim().into()),
        Field::Text("authorName", author_name.trim().into()),
        Field::Text("authorSocials", socials_json),
        Field::Text("closedSource", if closed_source { "true" } else { "false" }.into()),
        Field::File("dll", dll),
    ];
    let effective_source = if closed_source { String::new() } else { source };
    for (k, v) in [
        ("discordUsername", &discord_username),
        ("videoUrl", &video_url),
        ("source", &effective_source),
        ("updatesModId", &updates_mod_id),
    ] {
        if !v.trim().is_empty() {
            form.push(Field::Text(k, v.trim().into()));
        }
    }
    for (k, v) in [("ui", &ui_path), ("thumbnail", &thumbnail_path)] {
        if !v.trim().is_empty() {
            form.push(Field::File(k, PathBuf::from(v.trim())));
        }
    }
    // Without a token the server creates a developer account and returns its token.
    let v = crate::dev_account::call("POST", SUGGESTIONS_URL, dev_token.as_deref().unwrap_or(""), &form)
        .map_err(|e| tr!("native.dev.uploadFailed", error = e))?;
    if let Some(token) = v.get("devToken").and_then(|t| t.as_str()) {
        crate::dev_account::save_token(token)?;
    }
    Ok(if updates_mod_id.trim().is_empty() {
        tr!("native.dev.uploadedNewMod", name = name.trim())
    } else {
        tr!("native.dev.uploadedNewVersion", name = name.trim())
    })
}
