//! Custom models: folders next to the mod, in the same tree as the menu's lists.
//!
//! `custom_models/Clothes/Tops/T-shirts/<a name>/model.txt` is one model:
//!
//! ```text
//! name = My T-shirt
//! base = 7858010F
//! style = 44E21C90
//! ```
//!
//! `base` is the piece of the game it stands on, `style` (optional) its style. The model's own files
//! will lie in the same folder: `model.glb`, its shape. Without a shape a model looks like its base.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use viper::{Flow, Game};

pub const ROOT: &str = "custom_models";
/// The section that gets an example.
const EXAMPLE: &str = "Clothes/Tops/T-shirts";
pub const MODEL: &str = "model.txt";
/// Says that the tree was made, and for which list of sections.
const MADE: &str = "custom_models/_tree.txt";
const SHAPE: &str = "model.glb";
const PICTURES: [&str; 3] = ["texture.png", "texture.jpg", "texture.jpeg"];
const ABOUT: &str = "_read_me.txt";
/// Folders made on one call.
const AT_ONCE: usize = 8;

#[derive(Clone)]
pub struct Model {
    pub name: String,
    /// 0: none was chosen.
    pub base: u32,
    pub folder: String,
    /// The shape: a .glb file. The picture: texture.png or .jpg.
    pub file: Option<String>,
    pub picture: Option<String>,
    /// Bumps and shine: normal.png and shine.png.
    pub normal: Option<String>,
    pub shine: Option<String>,
    /// The colors that the picture's gray values stand for: palette.png.
    pub palette: Option<String>,
    /// Put on by the main menu's test button.
    pub test: bool,
    /// Keep the base's bumps and shine.
    pub keep_maps: bool,
    /// Parts of the body to hide, for a layer of it.
    pub hide: Vec<(u32, [u32; 8])>,
    /// Numbers of the material, by the hashes of their names.
    pub numbers: Vec<(u32, Vec<f32>)>,
    pub style: Option<u32>,
}

/// A name a folder can have.
pub fn folder_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '-' } else { c }).collect();
    t.trim().trim_end_matches(['.', ' ']).to_string()
}

/// The folders in `path`, and the models among them.
pub fn list(g: &Game<'_>, path: &str) -> (Vec<String>, Vec<Model>) {
    let (mut folders, mut models) = (Vec::new(), Vec::new());
    for e in g.mod_files(path).unwrap_or_default() {
        if !e.is_dir {
            continue;
        }
        let at = format!("{path}/{}", e.name);
        let files: Vec<String> =
            g.mod_files(&at).unwrap_or_default().into_iter().filter(|f| !f.is_dir).map(|f| f.name).collect();
        let file = files
            .iter()
            .filter(|f| f.to_lowercase().ends_with(".glb"))
            // Not the simpler copies an export makes.
            .min_by_key(|f| (f.to_lowercase() != SHAPE, f.len()))
            .map(|f| format!("{at}/{f}"));
        let one = |names: &[&str]| files.iter().find(|f| names.contains(&f.to_lowercase().as_str())).map(|f| format!("{at}/{f}"));
        let (picture, normal, shine, palette) = (one(&PICTURES), one(&["normal.png"]), one(&["shine.png"]), one(&["palette.png"]));
        match g.read_mod_text(&format!("{at}/{MODEL}")) {
            Ok(text) => match parse(&text, &e.name) {
                Some(m) => models.push(Model { file, picture, normal, shine, palette, ..m }),
                None => viper::log!("custom: {at}: no base in {MODEL}"),
            },
            Err(_) if file.is_some() || picture.is_some() => {
                let name = e.name.chars().take(40).collect();
                models.push(Model { name, file, picture, normal, shine, palette, ..Model::empty(&e.name) });
            }
            Err(_) => folders.push(e.name),
        }
    }
    folders.sort();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    (folders, models)
}

/// Whether there is a model anywhere in `path`.
pub fn filled(g: &Game<'_>, path: &str) -> bool {
    let (folders, models) = list(g, path);
    !models.is_empty() || folders.iter().any(|f| filled(g, &format!("{path}/{f}")))
}

/// The models with `test = yes`, anywhere in `path`.
pub fn tests(g: &Game<'_>, path: &str, out: &mut Vec<Model>) {
    let (folders, models) = list(g, path);
    out.extend(models.into_iter().filter(|m| m.test));
    for f in folders {
        tests(g, &format!("{path}/{f}"), out);
    }
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim(), 16).ok()
}

/// The layers of the body that a piece can hide: upper and lower.
pub const UPPER: u32 = 0xB4D9_D470;
pub const LOWER: u32 = 0xE062_2B84;

impl Model {
    /// Whether it is more than another name.
    pub fn changes(&self) -> bool {
        self.file.is_some()
            || self.picture.is_some()
            || self.normal.is_some()
            || self.shine.is_some()
            || !self.hide.is_empty()
            || !self.numbers.is_empty()
    }

    fn empty(folder: &str) -> Model {
        Model {
            name: folder.chars().take(40).collect(),
            base: 0,
            folder: folder.to_string(),
            file: None,
            picture: None,
            normal: None,
            shine: None,
            palette: None,
            test: false,
            keep_maps: false,
            hide: Vec::new(),
            numbers: Vec::new(),
            style: None,
        }
    }
}

/// Up to 64 hex digits, the highest bit first.
fn mask(v: &str) -> Option<[u32; 8]> {
    let v: String = v.chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
    if v.is_empty() || v.len() > 64 || !v.is_ascii() {
        return None;
    }
    let mut out = [0u32; 8];
    for (k, c) in v.bytes().rev().enumerate() {
        out[k / 8] |= (c as char).to_digit(16)? << (4 * (k % 8));
    }
    Some(out)
}

/// A parameter: its name, or its hash after `0x`.
fn parameter(name: &str) -> u32 {
    name.strip_prefix("0x").and_then(hex).unwrap_or_else(|| crate::catalog::name_hash(name))
}

fn parse(text: &str, folder: &str) -> Option<Model> {
    let mut m = Model::empty(folder);
    for l in text.trim_start_matches('\u{FEFF}').lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "name" if !v.is_empty() => m.name = v.chars().filter(|c| !c.is_control()).take(40).collect(),
            "base" => m.base = hex(v)?,
            "style" => m.style = hex(v),
            "test" => m.test = v.eq_ignore_ascii_case("yes"),
            "hide_upper" => m.hide.extend(mask(v).map(|b| (UPPER, b))),
            "hide_lower" => m.hide.extend(mask(v).map(|b| (LOWER, b))),
            k if k.starts_with("number.") => {
                let list: Vec<f32> = v.split([' ', ',']).filter_map(|x| x.trim().parse().ok()).filter(|x: &f32| x.is_finite()).take(4).collect();
                if !list.is_empty() {
                    m.numbers.push((parameter(&k[7..]), list));
                }
            }
            "keep_maps" => m.keep_maps = v.eq_ignore_ascii_case("yes"),
            _ => {}
        }
    }
    (m.base != 0).then_some(m)
}

/// A section of the menu: its folder, and some of its pieces (`ID  name`).
pub struct Section {
    pub path: String,
    pub pieces: Vec<(u32, String)>,
}

/// Makes the folders, a few on each call. Does nothing when they are there already.
pub fn make_tree(g: &Game<'_>, sections: Vec<Section>) {
    let mark = format!("{} sections, 3", sections.len());
    if g.read_mod_text(MADE).is_ok_and(|t| t.trim() == mark) {
        return;
    }
    let seen: BTreeSet<String> = BTreeSet::new();
    let (mut seen, mut at, mut failed, mut example) = (seen, 0usize, 0usize, false);
    g.every(60, move |g| {
        for _ in 0..AT_ONCE {
            let Some(s) = sections.get(at) else {
                let _ = g.write_mod_file(MADE, mark.as_bytes());
                viper::log!("custom: {} folders made, {failed} failed", seen.len());
                return Ok(Flow::Stop);
            };
            at += 1;
            let mut text = format!(
                "Custom models for this section go here.\r\n\r\nMake a folder with any name, and in it a file {MODEL}:\r\n\r\nname = My model\r\nbase = {}\r\n\r\nPut your 3D model next to it as model.glb (glTF binary, no compression). Without {MODEL}, a base is chosen for you.\r\nA picture goes there as texture.png. It shows only if the base has a picture of its own.\r\n\r\nbase is the ID of the piece it stands on. Some IDs of this section:\r\n",
                s.pieces.first().map_or(String::from("ID"), |p| format!("{:08X}", p.0))
            );
            for (id, name) in &s.pieces {
                text += &format!("{id:08X}  {name}\r\n");
            }
            // One model to begin with: a piece of the game under another name.
            if s.path.starts_with(EXAMPLE) && !example {
                if let Some((id, name)) = s.pieces.first() {
                    example = true;
                    let at = format!("{ROOT}/{}/Example/{MODEL}", s.path);
                    if g.read_mod_text(&at).is_err() {
                        let text = format!("name = My {name}
base = {id:08X}
");
                        let _ = g.write_mod_file(&at, text.as_bytes());
                    }
                }
            }
            match g.write_mod_file(&format!("{ROOT}/{}/{ABOUT}", s.path), text.as_bytes()) {
                Ok(()) => {
                    seen.insert(s.path.clone());
                }
                Err(_) => failed += 1,
            }
        }
        Ok(Flow::Continue)
    });
}
