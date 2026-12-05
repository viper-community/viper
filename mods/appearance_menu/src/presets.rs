//! Presets: one file each, in folders the player makes (`presets/<folder>/<name>.txt`).
//!
//! A preset is a whole look: the character, and every piece of clothing and of the body.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use viper::menu::{Input, Menu, Page, Row};
use viper::{Error, Game, Model, Result, ScriptHandle};

use crate::{custom, format_preset, page, parse_preset, say, Preset, Wardrobe, LEAD_MAN, LEAD_WOMAN, PRESET, PRESET_MOVE};

pub const ROOT: &str = "presets";
/// Where presets were kept before they were files of their own, and what that file becomes.
const OLD: &str = "presets.txt";
const OLD_KEPT: &str = "presets_before_folders.txt";
/// Which preset each hotkey wears.
const KEYS: &str = "preset_keys.txt";
pub const KEY_COUNT: usize = 5;
/// Keeps a folder without presets.
const FOLDER: &str = "_folder.txt";
const FOLDER_TEXT: &[u8] = b"Keeps this folder.\n";
/// The folder of those made in the launcher.
const LAUNCHER: &str = "From the launcher";
const EXT: &str = ".txt";
const DEEP: usize = 8;
/// Paths in the mod's folder can have 200 bytes.
const LONGEST: usize = 180;

/// Pages of folders: one for each level.
pub const PAGES: u32 = 300;
pub const LEVELS: u32 = 20;

/// What a row of a folder's page does.
#[derive(Clone)]
pub enum To {
    Save,
    NewFolder,
    Folder(String),
    Preset(String),
    Rename,
    Delete,
    Nothing,
}

/// An open folder.
pub struct Level {
    path: String,
    rows: Vec<To>,
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_string() } else { format!("{path}/{name}") }
}

fn full(path: &str) -> String {
    if path.is_empty() { ROOT.to_string() } else { format!("{ROOT}/{path}") }
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |x| x.0)
}

/// A file or folder name from what the player typed.
fn clean(s: &str) -> String {
    let s = custom::folder_name(&crate::clean_name(s));
    s.trim_start_matches(['_', ' ']).to_string()
}

/// The folders and presets right in `path`, without their endings.
fn list(g: &Game<'_>, path: &str) -> (Vec<String>, Vec<String>) {
    let (mut folders, mut presets) = (Vec::new(), Vec::new());
    for e in g.mod_files(&full(path)).unwrap_or_default() {
        if e.is_dir {
            // One that was deleted here leaves an empty folder.
            if !g.mod_files(&full(&join(path, &e.name))).unwrap_or_default().is_empty() {
                folders.push(e.name);
            }
        } else if let Some(n) = e.name.strip_suffix(EXT).filter(|n| !n.starts_with('_')) {
            presets.push(n.to_string());
        }
    }
    folders.sort_by_key(|n| n.to_lowercase());
    presets.sort_by_key(|n| n.to_lowercase());
    (folders, presets)
}

/// Every folder under `path`, and every preset, at any depth.
fn walk(g: &Game<'_>, path: &str, depth: usize, folders: &mut Vec<String>, presets: &mut Vec<String>) {
    let (f, p) = list(g, path);
    presets.extend(p.iter().map(|n| join(path, n)));
    for n in f {
        let at = join(path, &n);
        folders.push(at.clone());
        if depth < DEEP {
            walk(g, &at, depth + 1, folders, presets);
        }
    }
}

fn file(path: &str) -> String {
    format!("{}{EXT}", full(path))
}

fn taken(g: &Game<'_>, path: &str) -> bool {
    let (f, p) = list(g, parent(path));
    let n = last(path).to_lowercase();
    f.iter().chain(&p).any(|x| x.to_lowercase() == n)
}

fn read(g: &Game<'_>, path: &str) -> Option<Preset> {
    let text = g.read_mod_text(&file(path)).ok()?;
    let mut p = text.trim_start_matches('\u{FEFF}').lines().find_map(|l| parse_preset(l, false))?;
    p.name = last(path).to_string();
    Some(p)
}

fn write(g: &Game<'_>, path: &str, p: &Preset) -> Result<()> {
    g.write_mod_file(&file(path), (format_preset(p) + "\n").as_bytes())
}

/// The first of `name`, `name 2`, `name 3` that is free in `folder`.
fn free(g: &Game<'_>, folder: &str, name: &str) -> String {
    let mut at = join(folder, name);
    let mut n = 1;
    while taken(g, &at) {
        n += 1;
        at = join(folder, &format!("{name} {n}"));
    }
    at
}

/// Makes files of the presets an older version kept in one file.
fn bring_over(g: &Game<'_>) {
    let Ok(text) = g.read_mod_text(OLD) else { return };
    for p in text.lines().filter_map(|l| parse_preset(l, false)) {
        let name = clean(&p.name);
        let name = if name.is_empty() || reserved(&name) { String::from("Outfit") } else { name };
        if let Err(e) = write(g, &free(g, "", &name), &p) {
            viper::log!("presets: can't bring over {}: {e}", p.name);
            return;
        }
    }
    if g.write_mod_file(OLD_KEPT, text.as_bytes()).is_ok() {
        let _ = g.delete_mod_file(OLD);
    }
}

impl Wardrobe {
    pub fn read_presets(&mut self, g: &Game<'_>) {
        if core::mem::replace(&mut self.presets_read, true) {
            return;
        }
        bring_over(g);
        let keys = g.read_mod_text(KEYS).unwrap_or_default();
        self.preset_keys = keys.lines().map(|l| l.trim().to_string()).collect();
        self.preset_keys.resize(KEY_COUNT, String::new());
    }

    fn write_keys(&self, g: &Game<'_>) {
        let _ = g.write_mod_file(KEYS, (self.preset_keys.join("\n") + "\n").as_bytes());
    }

    /// Hotkeys follow a preset or a folder that moved (`None`: deleted).
    fn follow(&mut self, g: &Game<'_>, from: &str, to: Option<&str>) {
        let mut changed = false;
        for k in &mut self.preset_keys {
            let rest = if k == from { Some("") } else { k.strip_prefix(from).filter(|r| r.starts_with('/')) };
            let Some(new) = rest.map(|r| to.map_or(String::new(), |t| format!("{t}{r}"))) else { continue };
            *k = new;
            changed = true;
        }
        if changed {
            self.write_keys(g);
        }
    }

    fn preset(&self, g: &Game<'_>, path: &str) -> Option<Preset> {
        match path.strip_prefix(LAUNCHER).and_then(|p| p.strip_prefix('/')) {
            Some(n) => self.presets.iter().find(|p| p.name == n).cloned(),
            None => read(g, path),
        }
    }

    fn preset_row(&self, path: &str, label: &str) -> Row {
        let key = self.preset_keys.iter().position(|k| k == path).map_or(String::new(), |i| format!("key {}", i + 1));
        Row::submenu(label).detail(key).description("Opens this preset: wear, change, rename, move or delete it.")
    }

    fn folder_rows(&self, g: &Game<'_>, path: &str, find: &str) -> (Vec<Row>, Vec<To>) {
        let mut out: Vec<(Row, To)> = Vec::new();
        let launcher = path == LAUNCHER;
        let find = find.trim().to_lowercase();
        if !find.is_empty() {
            let (mut f, mut all) = (Vec::new(), Vec::new());
            if !launcher {
                walk(g, path, 0, &mut f, &mut all);
            }
            if path.is_empty() || launcher {
                all.extend(self.presets.iter().map(|p| join(LAUNCHER, &p.name)));
            }
            for p in all.into_iter().filter(|p| last(p).to_lowercase().contains(&find)) {
                let label = if parent(&p) == path { last(&p).to_string() } else { p.replace('/', " / ") };
                out.push((self.preset_row(&p, &label), To::Preset(p)));
            }
            return out.into_iter().unzip();
        }
        let own = !launcher;
        if own {
            let what = "Asks for a name, then saves everything: the character, all clothes, and the whole body.";
            out.push((Row::action("Save current look here...").description(what), To::Save));
            out.push((Row::action("New folder...").description("Asks for a name, then makes a folder here."), To::NewFolder));
        }
        let (folders, presets) =
            if launcher { (Vec::new(), self.presets.iter().map(|p| p.name.clone()).collect()) } else { list(g, path) };
        let nothing = folders.is_empty() && presets.is_empty() && (launcher || self.presets.is_empty());
        for n in folders {
            let at = join(path, &n);
            let (f, p) = list(g, &at);
            let row = Row::submenu(n).detail(format!("folder, {}", f.len() + p.len())).description("A folder of presets.");
            out.push((row, To::Folder(at)));
        }
        if path.is_empty() && !self.presets.is_empty() {
            let row = Row::submenu(LAUNCHER).detail(format!("folder, {}", self.presets.len()));
            out.push((row.description("Presets made in the launcher. They change only the clothes."), To::Folder(LAUNCHER.into())));
        }
        for n in presets {
            let at = join(path, &n);
            out.push((self.preset_row(&at, &n), To::Preset(at)));
        }
        if own && !path.is_empty() {
            out.push((Row::action("Rename this folder...").description("Closes the menu and asks for a new name."), To::Rename));
            out.push((Row::action("Delete this folder").description("Deletes the folder and every preset in it. Asks once more."), To::Delete));
        }
        if nothing && !own {
            out.push((Row::action("No presets here").description("Save a look first: open the menu and choose Presets."), To::Nothing));
        }
        out.into_iter().unzip()
    }

    /// The page of a folder.
    pub fn folder_page(&mut self, g: &Game<'_>, path: &str, level: usize) -> Page {
        let (rows, to) = self.folder_rows(g, path, "");
        self.levels.truncate(level);
        self.levels.push(Level { path: path.to_string(), rows: to });
        self.delete_asked = false;
        let name = if path.is_empty() { "Presets" } else { last(path) };
        page(PAGES + level as u32, name, rows).with_search()
    }

    /// Fills the open folder's page again: what was searched for, or all of it.
    pub fn folder_search(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, text: &str) {
        self.levels.truncate(level + 1);
        let Some(path) = self.levels.get(level).map(|l| l.path.clone()) else { return };
        let (rows, to) = self.folder_rows(g, &path, text);
        self.levels[level].rows = to;
        self.delete_asked = false;
        if let Some(p) = menu.page_mut() {
            if text.is_empty() {
                p.search = Some(String::new());
            }
            p.set_rows(rows);
        }
    }

    pub fn folder_event(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, row: usize) -> Result<()> {
        // Pages above this one were left.
        self.levels.truncate(level + 1);
        let Some(l) = self.levels.get(level) else { return Ok(()) };
        let (path, to) = (l.path.clone(), l.rows.get(row).cloned().unwrap_or(To::Nothing));
        let asked = core::mem::take(&mut self.delete_asked);
        match to {
            To::Folder(_) if level + 1 >= LEVELS as usize => say(g, "Folders can't go deeper"),
            To::Folder(at) => {
                let p = self.folder_page(g, &at, level + 1);
                menu.push(p);
            }
            To::Preset(at) => {
                self.preset_open = at;
                match self.preset_page(g) {
                    Some(p) => menu.push(p),
                    None => say(g, "This preset can't be read"),
                }
            }
            To::Save => {
                menu.close();
                self.ask_save(g, path)?;
            }
            To::NewFolder => {
                menu.close();
                self.ask_folder(g, path)?;
            }
            To::Rename => {
                menu.close();
                self.ask_rename_folder(g, path)?;
            }
            To::Delete if !asked => {
                self.delete_asked = true;
                let (mut f, mut p) = (Vec::new(), Vec::new());
                walk(g, &path, 0, &mut f, &mut p);
                if let Some(r) = menu.page_mut().and_then(|p| p.rows.get_mut(row)) {
                    r.label = format!("Delete {} presets: press Enter again", p.len());
                }
            }
            To::Delete => {
                let (mut f, mut p) = (alloc::vec![path.clone()], Vec::new());
                walk(g, &path, 0, &mut f, &mut p);
                for p in &p {
                    let _ = g.delete_mod_file(&file(p));
                }
                for f in &f {
                    let _ = g.delete_mod_file(&full(&join(f, FOLDER)));
                }
                self.follow(g, &path, None);
                say(g, &format!("Folder deleted: {}", last(&path)));
                if level == 0 {
                    // Opened here after typing a name: there is no page behind.
                    menu.close();
                } else {
                    menu.input(Input::Back);
                    self.folder_search(g, menu, level - 1, "");
                }
            }
            To::Nothing => {}
        }
        Ok(())
    }

    /// Opens the menu at a folder, for the same character, after a name was typed.
    fn back_to(&mut self, g: &Game<'_>, path: &str, other: Option<ScriptHandle>) {
        self.reopen = Some((path.to_string(), other));
        g.open_menu();
    }

    fn ask_save(&mut self, g: &Game<'_>, folder: String) -> Result<()> {
        let suggested = last(&free(g, &folder, "Outfit")).to_string();
        let this = self.this.clone();
        let other = self.other;
        g.ask_text("Preset name", &suggested, move |g, answer| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let mut w = this.borrow_mut();
            let mut done = Ok(());
            if let Some(text) = answer {
                let name = clean(&text);
                let at = join(&folder, &name);
                match refuse(g, &at, &name) {
                    Some(why) => say(g, why),
                    None => {
                        let now = core::mem::replace(&mut w.other, other);
                        done = w.save_to(g, &at);
                        w.other = now;
                    }
                }
            }
            w.back_to(g, &folder, other);
            done
        })
    }

    /// Saves everything the player looks like now.
    fn save_to(&self, g: &Game<'_>, path: &str) -> Result<()> {
        let model = self.subject(g)?.model()?.hash();
        let items = self.current(g)?.1;
        let name = last(path).to_string();
        write(g, path, &Preset { name, model, items, launcher: false, npc: true })?;
        say(g, &format!("Preset saved: {}", last(path)));
        Ok(())
    }

    fn ask_folder(&mut self, g: &Game<'_>, folder: String) -> Result<()> {
        let suggested = last(&free(g, &folder, "Folder")).to_string();
        let this = self.this.clone();
        let other = self.other;
        g.ask_text("Folder name", &suggested, move |g, answer| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let mut open = folder.clone();
            let mut done = Ok(());
            if let Some(text) = answer {
                let name = clean(&text);
                let at = join(&folder, &name);
                match refuse(g, &at, &name) {
                    Some(why) => say(g, why),
                    None => {
                        done = g.write_mod_file(&full(&join(&at, FOLDER)), FOLDER_TEXT);
                        if done.is_ok() {
                            open = at;
                        }
                    }
                }
            }
            this.borrow_mut().back_to(g, &open, other);
            done
        })
    }

    fn ask_rename_folder(&mut self, g: &Game<'_>, path: String) -> Result<()> {
        let this = self.this.clone();
        let was = last(&path).to_string();
        let other = self.other;
        g.ask_text("Folder name", &was, move |g, answer| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let mut w = this.borrow_mut();
            let mut open = path.clone();
            let mut done = Ok(());
            if let Some(text) = answer {
                let name = clean(&text);
                let at = join(parent(&path), &name);
                match refuse(g, &at, &name) {
                    Some(why) => say(g, why),
                    None => {
                        done = move_folder(g, &path, &at);
                        if done.is_ok() {
                            w.follow(g, &path, Some(&at));
                            open = at;
                        }
                    }
                }
            }
            w.back_to(g, &open, other);
            done
        })
    }

    fn preset_page(&self, g: &Game<'_>) -> Option<Page> {
        let at = &self.preset_open;
        let p = self.preset(g, at)?;
        let wear = if p.launcher {
            "Puts these clothes on. Made in the launcher; change or delete it there."
        } else {
            "Loads everything: the character, all clothes and the whole body."
        };
        let key = self.preset_keys.iter().position(|k| k == at).map_or(String::from("none"), |i| format!("Wear Preset {}", i + 1));
        let mut rows = alloc::vec![
            Row::action("Wear").detail(format!("{} pieces", p.items.len())).description(wear),
            Row::action("Hotkey").detail(key).description("Choose to go through the five preset hotkeys. The keys themselves are set in the launcher."),
        ];
        if !p.launcher {
            rows.push(Row::action("Replace with the look now").description("Keeps the name, but saves how this character looks now in it. The old look is lost."));
            rows.push(Row::action("Rename...").description("Closes the menu and asks for a new name."));
            rows.push(Row::submenu("Move to a folder").description("Puts this preset in another folder."));
            rows.push(Row::action("Delete").description("Asks once more. A deleted preset can't be brought back."));
        }
        Some(page(PRESET, last(at), rows))
    }

    pub fn preset_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let at = self.preset_open.clone();
        let asked = core::mem::take(&mut self.delete_asked);
        match row {
            0 => {
                let p = self.preset(g, &at).ok_or(Error::NotFound)?;
                self.wear(g, p)?;
            }
            1 => {
                let now = self.preset_keys.iter().position(|k| *k == at);
                if let Some(i) = now {
                    self.preset_keys[i].clear();
                }
                let next = now.map_or(0, |i| i + 1);
                if let Some(k) = self.preset_keys.get_mut(next) {
                    *k = at;
                }
                self.write_keys(g);
                let rows = self.preset_page(g).map(|p| p.rows).unwrap_or_default();
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            2 => self.save_to(g, &at)?,
            3 => {
                menu.close();
                let this = self.this.clone();
                let was = last(&at).to_string();
                let other = self.other;
                g.ask_text("Preset name", &was, move |g, answer| {
                    let Some(this) = this.upgrade() else { return Ok(()) };
                    let mut w = this.borrow_mut();
                    let mut done = Ok(());
                    if let Some(text) = answer {
                        let name = clean(&text);
                        let to = join(parent(&at), &name);
                        match refuse(g, &to, &name) {
                            Some(why) => say(g, why),
                            None => done = w.move_preset(g, &at, &to),
                        }
                    }
                    w.back_to(g, parent(&at), other);
                    done
                })?;
            }
            4 => {
                let mut f = alloc::vec![String::new()];
                walk(g, "", 0, &mut f, &mut Vec::new());
                f.retain(|f| f != parent(&at));
                let label = |f: &String| if f.is_empty() { String::from("No folder") } else { f.replace('/', " / ") };
                let mut rows: Vec<Row> = f.iter().map(|f| Row::action(label(f)).description("Moves the preset here.")).collect();
                if rows.is_empty() {
                    rows.push(Row::action("No other folders").description("Make one first: New folder."));
                }
                self.move_to = f;
                menu.push(page(PRESET_MOVE, "Move to", rows));
            }
            _ if !asked => {
                self.delete_asked = true;
                if let Some(r) = menu.page_mut().and_then(|p| p.rows.get_mut(row)) {
                    r.label = "Delete: press Enter again".into();
                }
            }
            _ => {
                g.delete_mod_file(&file(&at))?;
                self.follow(g, &at, None);
                say(g, &format!("Preset deleted: {}", last(&at)));
                menu.input(Input::Back);
                let level = self.levels.len().saturating_sub(1);
                self.folder_search(g, menu, level, "");
            }
        }
        Ok(())
    }

    pub fn move_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(folder) = self.move_to.get(row).cloned() else { return Ok(()) };
        let at = self.preset_open.clone();
        let to = free(g, &folder, last(&at));
        if file(&to).len() > LONGEST {
            say(g, "The names are too long");
            return Ok(());
        }
        self.move_preset(g, &at, &to)?;
        say(g, "Preset moved");
        // Back past the preset's own page, which is in another place now.
        menu.input(Input::Back);
        menu.input(Input::Back);
        let level = self.levels.len().saturating_sub(1);
        self.folder_search(g, menu, level, "");
        Ok(())
    }

    fn move_preset(&mut self, g: &Game<'_>, from: &str, to: &str) -> Result<()> {
        let data = g.read_mod_file(&file(from))?;
        g.write_mod_file(&file(to), &data)?;
        g.delete_mod_file(&file(from))?;
        self.follow(g, from, Some(to));
        Ok(())
    }

    /// Wears the preset of a hotkey.
    pub fn wear_key(&mut self, g: &Game<'_>, key: usize) -> Result<()> {
        if let Err(why) = self.load(g) {
            return Err(Error::Refused(why));
        }
        self.read_presets(g);
        let at = self.preset_keys.get(key).cloned().unwrap_or_default();
        match self.preset(g, &at).filter(|_| !at.is_empty()) {
            Some(p) => self.wear(g, p),
            None => {
                say(g, &format!("No preset has hotkey {}", key + 1));
                Ok(())
            }
        }
    }

    /// Loads everything in a preset. One from the launcher has only clothes.
    fn wear(&mut self, g: &Game<'_>, p: Preset) -> Result<()> {
        let model = self.subject(g)?.model()?.hash();
        if p.model == 0 {
            let (who, now) = self.current(g)?;
            let items = self.redress(&now, &p.items);
            self.change(g, who, &now, items, format!("Wearing preset: {}", p.name));
            return Ok(());
        }
        if p.model == model {
            let (who, now) = self.current(g)?;
            self.change(g, who, &now, p.items, format!("Wearing preset: {}", p.name));
            return Ok(());
        }
        // The player's own character is brought back rather than made anew.
        let lead = p.model == LEAD_MAN.hash() || p.model == LEAD_WOMAN.hash();
        if self.other.is_some() || !lead || !g.player_model_changed() {
            return self.become_npc(g, Model::from_hash(p.model), Some(p));
        }
        self.npc_job += 1;
        self.leave_previews(g);
        g.restore_player_model()?;
        self.release_npc();
        let (this, job) = (self.this.clone(), self.npc_job);
        let mut p = Some(p);
        g.after(500, move |g| {
            let (Some(this), Some(p)) = (this.upgrade(), p.take()) else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.npc_job != job {
                return Ok(());
            }
            if g.player()?.model()?.hash() == p.model {
                w.npc_arrived(g, Some(p))
            } else {
                w.become_npc(g, Model::from_hash(p.model), Some(p))
            }
        });
        Ok(())
    }
}

/// Why a name can't be used, if it can't.
fn refuse(g: &Game<'_>, at: &str, name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("Type a name first")
    } else if reserved(name) {
        Some("Windows keeps that name for itself")
    } else if file(at).len() > LONGEST || at.split('/').count() > DEEP {
        Some("The names are too long, or the folders too deep")
    } else if taken(g, at) || at.eq_ignore_ascii_case(LAUNCHER) {
        Some("That name is taken")
    } else {
        None
    }
}

/// Names Windows uses for devices.
fn reserved(name: &str) -> bool {
    let n = name.split('.').next().unwrap_or(name).trim().to_uppercase();
    let port = n.len() == 4 && (n.starts_with("COM") || n.starts_with("LPT")) && n.ends_with(|c: char| c.is_ascii_digit());
    port || ["CON", "PRN", "AUX", "NUL"].contains(&n.as_str())
}

fn move_folder(g: &Game<'_>, from: &str, to: &str) -> Result<()> {
    let (mut folders, mut presets) = (alloc::vec![from.to_string()], Vec::new());
    walk(g, from, 0, &mut folders, &mut presets);
    let new = |p: &str| format!("{to}{}", &p[from.len()..]);
    if folders.iter().chain(&presets).any(|p| file(&new(p)).len() > LONGEST) {
        return Err(Error::Refused("the names are too long"));
    }
    // Everything is copied before anything is deleted.
    for p in &presets {
        g.write_mod_file(&file(&new(p)), &g.read_mod_file(&file(p))?)?;
    }
    for f in &folders {
        g.write_mod_file(&full(&join(&new(f), FOLDER)), FOLDER_TEXT)?;
    }
    for p in &presets {
        g.delete_mod_file(&file(p))?;
    }
    for f in &folders {
        let _ = g.delete_mod_file(&full(&join(f, FOLDER)));
    }
    Ok(())
}
