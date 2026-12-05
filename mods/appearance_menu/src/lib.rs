//! Appearance Menu: wear any clothing item the game has, listed by name. **F8** opens it
//! (arrows / Enter / Backspace; on a list, type to search).

#![no_std]

extern crate alloc;

mod about;
mod camera;
mod catalog;
mod copy;
mod guard;
mod trace;
mod custom;
mod fast;
mod geo;
mod kinds;
mod npcs;
mod mesh;
mod other;
mod presets;
mod screen;
mod sets;
mod window;
mod words;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::{Rc, Weak};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;
use core::sync::atomic::{AtomicBool, Ordering};

use viper::appearance::{Item, Outfit};
use viper::menu::{Event, Input, Menu, MenuHandler, Page, Row};
use viper::{Error, Flow, Game, Key, Mod, Model, Result, ScriptHandle};

viper::register!(register);

fn register(m: &mut Mod) {
    // Before any save is loaded: saves may name custom pieces.
    guard::start();
    // Settings: mods/viper_appearance_menu.toml, [keys] and [mod] (see viper_appearance_menu.ui.html).
    NOTIFY.store(m.setting_bool("notifications").unwrap_or(false), Ordering::Relaxed);
    let presets = (1..=20)
        .filter_map(|i| m.setting(&format!("preset_{i}")).and_then(|v| parse_preset(v, true)))
        .collect();
    let seconds = m.setting_u64("preview_seconds").unwrap_or(20).clamp(5, 120);
    let wardrobe = Wardrobe {
        mine_only: m.setting_bool("only_my_character").unwrap_or(true),
        replace: m.setting_bool("replace_same_place").unwrap_or(true),
        show_codes: m.setting_bool("show_codes").unwrap_or(true),
        show_unsorted: m.setting_bool("show_unsorted").unwrap_or(true),
        preview_on: m.setting_bool("preview").unwrap_or(true),
        camera_on: m.setting_bool("menu_camera").unwrap_or(true),
        shop_on: m.setting_bool("wardrobe_screen").unwrap_or(true),
        preview_ms: seconds * 1000,
        presets,
        ..Wardrobe::default()
    };
    let wardrobe = Rc::new_cyclic(|this| RefCell::new(Wardrobe { this: this.clone(), ..wardrobe }));
    m.menu(Key::F8, SharedMenu(wardrobe.clone()));
    for i in 0..5 {
        let w = wardrobe.clone();
        m.unbound_action(&format!("preset_{}", i + 1), move |g| w.borrow_mut().wear_key(g, i));
    }
    let slot = wardrobe.borrow().scan.clone();
    let window = wardrobe.borrow().window.clone();
    m.unbound_action("rescan", move |g| {
        if slot.borrow().is_some() {
            return sets::toggle(&slot, &window, g);
        }
        let slot = slot.clone();
        let bar = window.clone();
        window::confirm(g, &window, "Rescan", RESCAN_TEXT, move |g, yes| if yes { sets::toggle(&slot, &bar, g) } else { Ok(()) })
    });
    let w = wardrobe.clone();
    m.on_unload(move |g| {
        let w = w.borrow();
        w.screen.hide(g);
        w.camera.off(g);
        w.show_originals(g);
        mesh::undo(&w.mesh);
        Ok(())
    });
    m.unbound_action("restore", move |g| wardrobe.borrow_mut().put_back(g));
}

/// What the player reads before a rescan.
const RESCAN_TEXT: &str = "You don't need this to play: the list is built in. Use it only if a game update added new clothes.

WHAT HAPPENS
- You are moved high into the air and can't be hurt. Traffic is turned off.
- The game loads the clothes of every NPC, one set after another. This takes about 50 minutes.
- A progress bar stays on screen. What is found is saved all the time.
- At the end you are put back where you were.

BEFORE YOU START
- Save your game and finish any mission.
- Get out of your vehicle and stand in a quiet place.
- Don't pause or minimise the game while it runs.

TO STOP
- Choose this row in the menu again. Next time it goes on from there.";

/// Whether to show messages on screen (they always go to the log).
static NOTIFY: AtomicBool = AtomicBool::new(false);

/// The menu, sharing the wardrobe with the hotkey action.
struct SharedMenu(Rc<RefCell<Wardrobe>>);

impl MenuHandler for SharedMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        let mut w = self.0.borrow_mut();
        let reopen = w.reopen.take();
        match &reopen {
            Some((_, who)) => w.other = *who,
            None => w.pick(g)?,
        }
        let page = w.open(g)?;
        w.hold_other(g);
        w.rest_camera(g);
        Ok(match reopen {
            Some((path, _)) => w.folder_page(g, &path, 0),
            None => page,
        })
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        self.0.borrow_mut().event(g, menu, event)
    }

    fn closed(&mut self, g: &Game<'_>) {
        let mut w = self.0.borrow_mut();
        w.leave_shop(g);
        w.camera.off(g);
        w.free_other(g);
    }
}

const LEAD_MAN: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LEAD_WOMAN: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

/// Body places. A new piece replaces what is worn in the same place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Top,
    Jacket,
    BaseTop,
    Armor,
    Bottom,
    BaseBottom,
    Full,
    Bra,
    Undies,
    Socks,
    Feet,
    Head,
    Eyes,
    Mask,
    Ears,
    Hands,
    Wrist,
    Watch,
    Neck,
    Rings,
    Piercing,
    Nails,
    Other,
    /// Not clothing (hair, body parts) or of an unknown kind: never replaced or stripped.
    Body,
}

/// `(name prefix, kind shown, place)`; the longest matching prefix wins.
const KINDS: &[(&str, &str, Slot)] = &[
    ("TSHIRT", "T-shirts", Slot::Top),
    ("TANKTOP", "Tank tops", Slot::Top),
    ("SHIRT", "Shirts", Slot::Top),
    ("SWEATSHIRT", "Sweatshirts", Slot::Top),
    ("HOODIE", "Hoodies", Slot::Top),
    ("BODICE", "Bodices", Slot::Top),
    ("JACKET", "Jackets", Slot::Jacket),
    ("GILET", "Gilets", Slot::Jacket),
    ("BASETOP", "Base layer tops", Slot::BaseTop),
    ("BASETOPS", "Base layer tops", Slot::BaseTop),
    ("ARMOR", "Body armor", Slot::Armor),
    ("ARMORTORSO", "Torso", Slot::Armor),
    ("ARMORARM", "Arms", Slot::Armor),
    ("ARMORLEG", "Legs", Slot::Armor),
    ("PANTS", "Pants", Slot::Bottom),
    ("SHORTS", "Shorts", Slot::Bottom),
    ("SKIRT", "Skirts", Slot::Bottom),
    ("BASEBOTTOM", "Leggings & tights", Slot::BaseBottom),
    ("BASEBOTTOMS", "Leggings & tights", Slot::BaseBottom),
    ("DRESS", "Dresses", Slot::Full),
    ("FULLBODY", "Full body", Slot::Full),
    ("COSTUME", "Costumes", Slot::Full),
    ("SWIMSUIT", "Swimsuits", Slot::Full),
    ("LINGERIE", "Lingerie", Slot::Bra),
    ("BRA", "Bras", Slot::Bra),
    ("UNDIES", "Underwear", Slot::Undies),
    ("SOCKS", "Socks", Slot::Socks),
    ("SHOES", "Shoes", Slot::Feet),
    ("BOOTS", "Boots", Slot::Feet),
    ("HAT", "Hats", Slot::Head),
    ("HELMET", "Helmets", Slot::Head),
    ("BANDANA", "Bandanas", Slot::Head),
    ("SHADES", "Sunglasses", Slot::Eyes),
    ("SPECS", "Glasses", Slot::Eyes),
    ("GOGGLES", "Goggles", Slot::Eyes),
    ("MASKS", "Masks", Slot::Mask),
    ("WRAP", "Face wraps", Slot::Mask),
    ("HEADPHONES", "Headphones", Slot::Ears),
    ("GLOVES", "Gloves", Slot::Hands),
    ("WATCH", "Watches", Slot::Watch),
    ("BRACELET", "Bracelets", Slot::Wrist),
    ("BRACELETLEFT", "Left bracelets", Slot::Wrist),
    ("NECKLACE", "Necklaces", Slot::Neck),
    ("RINGS", "Rings", Slot::Rings),
    ("PIERCING", "Piercings", Slot::Piercing),
    ("FINGERNAILS", "Fingernails", Slot::Nails),
    ("TOENAILS", "Toenails", Slot::Nails),
    ("PIERCINGINVEARLOBES", "Piercings / Earlobes", Slot::Piercing),
    ("TOWEL", "Towels", Slot::Other),
    ("TEETHACCS", "Grills", Slot::Other),
];
const OTHER: &str = "Other";
const BODY: &str = "Unsorted body";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Man,
    Woman,
    Anyone,
}

impl Who {
    fn text(self) -> &'static str {
        match self {
            Who::Man => "Male lead",
            Who::Woman => "Female lead",
            Who::Anyone => "",
        }
    }
}

struct Piece {
    hash: u32,
    label: String,
    raw: String,
    /// What a search looks through, lower case.
    haystack: String,
    kind: &'static str,
    /// The game's kind of piece (a hash: the game has no names for kinds).
    kind_hash: u32,
    slot: Slot,
    /// The exact type (e.g. PIERCINGSHOOP), for places that hold several things.
    ty: String,
    who: Who,
    variants: Vec<u32>,
    /// What the game says about its color, material and style.
    look: Vec<u32>,
    /// Hair, skin, body parts: never listed as worn, never taken off by a change.
    body: bool,
    /// The NPC clothing set it comes from (an index in the cache), if known.
    source: Option<usize>,
}

struct Set {
    hash: u32,
    who: Who,
    label: String,
    raw: String,
    haystack: String,
    items: Vec<(u32, u32)>,
}

fn say(g: &Game<'_>, msg: &str) {
    viper::log!("{msg}");
    if NOTIFY.load(Ordering::Relaxed) {
        let _ = g.notify(msg);
    }
}

/// The menu font only has Latin letters.
fn drawable(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().all(|c| matches!(c, '\u{20}'..='\u{7E}' | '\u{A0}'..='\u{FF}' | '\u{2026}' | '\u{203A}'))
}

/// How many letters of the large title font fit in the menu.
const TITLE: usize = 15;

fn title(t: &str) -> String {
    if t.chars().count() <= TITLE {
        return t.to_string();
    }
    let mut out: String = t.chars().take(TITLE - 1).collect::<String>().trim_end().to_string();
    out.push('\u{2026}');
    out
}

/// A page whose title fits.
fn page(id: u32, name: impl AsRef<str>, rows: Vec<Row>) -> Page {
    Page::new(id, title(name.as_ref()), rows)
}

fn capital(s: &str) -> String {
    let s = s.to_lowercase();
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// `JACKETBOMBER` -> (kind, place, "Bomber").
fn classify(ty: &str) -> (&'static str, Slot, String) {
    match KINDS.iter().filter(|k| ty.starts_with(k.0)).max_by_key(|k| k.0.len()) {
        Some(&(p, kind, slot)) => (kind, slot, capital(&ty[p.len()..])),
        None => (OTHER, Slot::Other, capital(ty)),
    }
}

/// The name the game shows for `hash`, if it has one the menu can draw.
fn game_name(g: &Game<'_>, hash: u32) -> Option<String> {
    let info = g.item_info(viper::items::Item::from_hash(hash));
    info.and_then(|i| i.name).or_else(|| g.text(hash)).filter(|s| drawable(s))
}

fn piece(g: &Game<'_>, r: catalog::Raw, kind_name: Option<&String>) -> Piece {
    let body = r.name.strip_prefix("GARMENT_").unwrap_or(&r.name);
    let body = body.strip_prefix("S01_").unwrap_or(body);
    let parts: Vec<&str> = body.split('_').collect();
    let ty = parts.first().copied().unwrap_or("").to_string();
    let who = if parts.contains(&"MR1") {
        Who::Man
    } else if parts.contains(&"FR1") {
        Who::Woman
    } else {
        Who::Anyone
    };
    let (kind, slot, what) = if r.name.starts_with("GARMENT_") {
        classify(&ty)
    } else {
        // Other characters' pieces are named differently: look for a kind anywhere in the name.
        // Other characters' pieces are named differently: look for a kind in the name, then in the
        // name of the piece's kind.
        let kind_words = kind_name.map(|k| k.split('_').collect::<Vec<_>>()).unwrap_or_default();
        match parts.iter().chain(kind_words.iter()).map(|p| classify(p)).find(|c| c.0 != OTHER) {
            Some((kind, slot, _)) => (kind, slot, String::new()),
            None if r.body => (BODY, Slot::Body, String::new()),
            None => (OTHER, Slot::Other, String::new()),
        }
    };
    let rest: Vec<String> =
        parts.iter().skip(usize::from(r.name.starts_with("GARMENT_"))).filter(|p| !matches!(**p, "MR1" | "FR1")).map(|p| capital(p)).collect();
    let code = format!("{kind} {what} {}", rest.join(" "));
    let code = code.split_whitespace().collect::<Vec<_>>().join(" ");
    let label = game_name(g, r.hash).unwrap_or_else(|| code.clone());
    let haystack = format!("{label} {code} {} {:08x}", r.name, r.hash).to_lowercase();
    let (kind, slot) = if r.body { (BODY, Slot::Body) } else { (kind, slot) };
    Piece { hash: r.hash, label, raw: r.name, haystack, kind, kind_hash: r.kind, slot, ty, who, variants: r.variants, look: r.look, body: r.body, source: None }
}

/// Words in a body piece's name that say what it is, without the game's markers.
fn body_words(raw: &str) -> Vec<&str> {
    raw.split('_')
        .filter(|w| w.len() > 1 && w.chars().all(|c| c.is_ascii_alphabetic()))
        .filter(|w| !matches!(*w, "S01" | "MR1" | "FR1" | "GARMENT" | "COSMETIC" | "GROOM" | "GROOMCOLOR"))
        .collect()
}

/// Places on the body: a name with one of them says where the piece goes.
const PLACES: &[&str] = &[
    "ARM", "BACK", "CHEST", "ELBOW", "FACE", "FEET", "FOOT", "HAND", "HEAD", "LEG", "NECK", "STOMACH", "TORSO", "WRIST",
];

/// A section name for a kind of body piece, from the names of its pieces: the words most of them
/// share (`TATTOO_HAND_LT_KNUC_...` -> "Tattoo Hand Left Knuckles"). Names that say a place on the
/// body win over the others (a tattoo design's name doesn't say where it goes).
fn section_name(names: &[&str]) -> Option<String> {
    let all: Vec<Vec<&str>> = names.iter().map(|n| body_words(n)).filter(|w| !w.is_empty()).collect();
    let placed: Vec<&Vec<&str>> = all.iter().filter(|w| w.iter().any(|x| PLACES.contains(x))).collect();
    let pick: Vec<&Vec<&str>> = if placed.is_empty() { all.iter().collect() } else { placed };
    let first = pick.first()?;
    let need = (pick.len() * 6).div_ceil(10).max(1);
    let common: Vec<&str> = first.iter().copied().filter(|w| pick.iter().filter(|p| p.contains(w)).count() >= need).collect();
    let words = if common.is_empty() { first.iter().copied().take(2).collect() } else { common };
    let nice = |w: &str| match w {
        "LT" => "Left".to_string(),
        "RT" => "Right".to_string(),
        "UPR" => "Upper".to_string(),
        "LWR" => "Lower".to_string(),
        "BCK" => "Back".to_string(),
        "CTR" => "Center".to_string(),
        "KNUC" => "Knuckles".to_string(),
        w => capital(w),
    };
    let mut out: Vec<String> = Vec::new();
    for w in words.iter().map(|w| nice(w)) {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    Some(out.join(" "))
}

fn matches(haystack: &str, query: &str) -> bool {
    let q = query.to_lowercase();
    q.split_whitespace().all(|w| haystack.contains(w))
}

/// Something that can be put on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Piece index, style index.
    Piece(usize, usize),
    Set(usize),
}

/// A try-on: undone unless the player keeps it.
struct Preview {
    who: ScriptHandle,
    base: Vec<Item>,
    list: Vec<Choice>,
    pos: usize,
    /// Tells an old timer from the current one.
    id: u64,
}

/// The wardrobe screen: the choices are `Preview::list`.
struct Shop {
    title: String,
    sub: String,
    /// The choices the search leaves.
    shown: Vec<usize>,
    search: String,
    /// The section to look at, when the choices themselves don't say.
    place: String,
    /// What the choices are called, if not as the game's pieces (custom models).
    names: Vec<String>,
}

/// A change of clothes to send to the game.
#[derive(Clone)]
struct Job {
    who: ScriptHandle,
    items: Vec<Item>,
    what: String,
}

#[derive(Clone)]
struct Preset {
    name: String,
    /// The model it was saved on (0: any; only clothes are changed).
    model: u64,
    items: Vec<Item>,
    /// Made in the launcher: read-only in the game.
    launcher: bool,
    /// Also the NPC: wearing it turns the player into that model.
    npc: bool,
}

/// How long Test pieces waits for the copies of the models to load.
const TEST_COPY_MS: u64 = 15_000;

#[derive(Default)]
struct Wardrobe {
    this: Weak<RefCell<Wardrobe>>,
    pieces: Vec<Piece>,
    by_hash: BTreeMap<u32, usize>,
    sets: Vec<Set>,
    variant_names: BTreeMap<u32, String>,
    /// What each character (also an NPC the player has become) wore before the first change here.
    before: Vec<(ScriptHandle, Vec<Item>)>,
    mine_only: bool,
    replace: bool,
    /// Show the game's internal names under the list.
    show_codes: bool,
    /// List hair, body parts and pieces of an unknown kind.
    show_unsorted: bool,
    preview_on: bool,
    /// Choose on the wardrobe screen instead of the menu's lists.
    shop_on: bool,
    /// The camera in front of the character is on while the menu is open.
    camera_on: bool,
    shop: Option<Shop>,
    screen: screen::Shared,
    camera: camera::Shared,
    preview_ms: u64,
    preview: Option<Preview>,
    next_id: u64,
    /// The change that is being loaded, and its number: a newer change takes its place.
    busy: Option<Job>,
    job: u64,
    /// When each set was last needed, to let go of the oldest.
    used: BTreeMap<usize, u64>,
    uses: u64,
    near: Vec<Item>,
    read_at: u64,
    /// Made in the launcher.
    presets: Vec<Preset>,
    presets_read: bool,
    preset_open: String,
    /// The open folders of presets, and the folders a preset can be moved to.
    levels: Vec<presets::Level>,
    move_to: Vec<String>,
    /// The preset of each hotkey.
    preset_keys: Vec<String>,
    /// The folder to open the menu at.
    reopen: Option<(String, Option<ScriptHandle>)>,
    delete_asked: bool,
    /// The open sections, one for each level of the menu.
    tree: Vec<Node>,
    /// The open folders of custom models: each level's path and what its rows open.
    custom: Vec<(String, Vec<Option<String>>)>,
    group: Group,
    /// The kind of the open list (`None`: the whole group).
    kind: Option<String>,
    /// Only pieces right in the section, not in those under it.
    exact: bool,
    shown: Vec<usize>,
    sets_shown: Vec<usize>,
    styles_of: usize,
    worn: Vec<Item>,
    /// How many pieces the game listed when the list was read.
    listed: usize,
    /// What the player called a kind of piece, and whether they said it is clothes.
    labels: BTreeMap<u32, (String, bool)>,
    /// Everything on the character that is not in "Wearing now".
    body_items: Vec<Item>,
    body_open: usize,
    cache: Option<sets::Cache>,
    /// Requests for the sets that worn pieces come from.
    holds: BTreeMap<usize, u16>,
    /// Outfits streamed in for what the player may choose next, and those still waiting for a set.
    prepared: Vec<fast::Ready>,
    expecting: Vec<Vec<Item>>,
    scan: sets::Slot,
    window: window::Shared,
    mesh: mesh::Shared,
    /// The shapes of the custom models on the wardrobe screen: name and file.
    custom_files: Vec<Option<custom::Model>>,
    /// NPC models: what to show, the group and section they are in.
    npcs: Vec<(Model, String, u8, &'static str)>,
    npc_group: u8,
    npc_sections: Vec<&'static str>,
    npc_section: &'static str,
    npcs_shown: Vec<usize>,
    random: u64,
    /// Counts NPC choices: a newer one takes the place of one still loading.
    npc_job: u64,
    /// The request for the set the player's NPC wears, and which of its model's sets it is.
    npc_hold: Option<u16>,
    /// The character the menu is for, if it isn't the player.
    other: Option<ScriptHandle>,
    /// Requests for the own sets of others, and what everyone dressed here wears.
    other_sets: Vec<u16>,
    worn_by: Vec<(ScriptHandle, Vec<Item>)>,
    /// Everyone else who was dressed: what they wore before, and now.
    others: Vec<other::Dressed>,
    other_job: u64,
    other_watch: bool,
    /// Copies of base models made for custom pieces, and the character Test pieces made.
    copies: Vec<copy::Copy>,
    test_clone: Option<ScriptHandle>,
    npc_set: usize,
    /// The kinds of parts the current body has, and whether it is a woman's (`None`: unknown).
    own: BTreeSet<u32>,
    female: Option<bool>,
    /// The last change sent: the game takes a moment to show it.
    last: Option<(Job, u64)>,
}

/// A section of the lists that is open in the menu.
struct Node {
    group: Group,
    rows: Vec<Branching>,
}

/// What a row of a section opens.
enum Branching {
    Section(String),
    List(String, bool),
}

/// Which pieces a list shows.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Group {
    #[default]
    All,
    Components,
    Props,
    /// Hair, skin and body parts.
    Body,
    /// What the sets of the current body have.
    OwnClothes,
    OwnBody,
    /// Everything, also pieces without a name, by ID.
    Ids,
}

const MAIN: u32 = 0;
const LIST: u32 = 2;
const STYLES: u32 = 3;
const SETS: u32 = 4;
const WORN: u32 = 5;
const PREVIEW: u32 = 6;
const IDS: u32 = 7;
const PRESET_MOVE: u32 = 8;
const PRESET: u32 = 9;
const BODY_EDITOR: u32 = 10;
const BODY_PIECE: u32 = 11;

const CLOTHES: u32 = 13;
const BODY_MENU: u32 = 14;
const NPC: u32 = 15;
const SETTINGS: u32 = 16;
const NPC_SECTIONS: u32 = 17;
const NPC_LIST: u32 = 18;
/// Sections of pieces: this page, and one more for each level down.
const TREE: u32 = 100;
/// Folders of custom models, the same way.
const CUSTOM: u32 = 200;
const CUSTOM_END: u32 = 220;
/// The wardrobe screen.
const SHOP: u32 = 20;
const TREE_END: u32 = 120;

/// What a row of the menu tree does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Go {
    Presets,
    Npc,
    Clothes,
    Body,
    Settings,
    Custom,
    Back,
    Worn,
    OwnClothes,
    Components,
    Props,
    Sets,
    OwnSet,
    All,
    Ids,
    BodyWorn,
    OwnBody,
    BodyAll,
    Random,
    People,
    Animals,
    Others,
    Me,
    Rescan,
    TogglePreview,
    ToggleShop,
    ToggleCamera,
    ToggleMine,
    ToggleReplace,
    Test,
}

type Branch = &'static [(Go, &'static str, &'static str)];

const MAIN_ROWS: Branch = &[
    (Go::Presets, "Presets", "Save your whole look under a name, in folders, and put it on again later."),
    (Go::Npc, "NPC", "Become any person or animal in the game, or go back to your own character."),
    (Go::Clothes, "Clothes", "See what you wear, take it off, and try on any clothes or accessories."),
    (Go::Body, "Body editor", "Change the body itself: head, shape, hair, makeup, skin, tattoos."),
    (Go::Custom, "Custom models", "Your own models from the custom_models folder, sorted as the clothes and body parts are."),
    (Go::Back, "Put everything back", "Gives this character the clothes and body from before the first change you made here."),
    (Go::Settings, "Settings", "How trying on works, what the lists show, and a tool for debugging."),
    (Go::Test, "Test pieces", "Takes off all clothes and puts on the custom models that have test = yes in their model.txt."),
];
const CLOTHES_ROWS: Branch = &[
    (Go::Worn, "Wearing now", "Everything this character wears. Choose a piece to take it off."),
    (Go::OwnClothes, "Clothes that fit", "All clothes and accessories made for a man or a woman, whichever you are now."),
    (Go::OwnSet, "Next outfit of this body", "Puts on the next complete outfit the game has for this character. Choose again for another."),
    (Go::Components, "All clothing", "All clothes in the game by kind. Those made for another body may look wrong."),
    (Go::Props, "All accessories", "Hats, glasses, masks, jewelry, bags and gear, by kind."),
    (Go::Sets, "Ready-made outfits", "Complete outfits from the game. One replaces everything you wear."),
    (Go::All, "Search everything", "One long list of all clothes. Type a part of a name, color or ID."),
    (Go::Ids, "By ID", "For people who know the ID of a piece: type it, or browse every piece by ID."),
];
const BODY_ROWS: Branch = &[
    (Go::BodyWorn, "On this body now", "Every part this body is made of. Choose one to swap, restyle, hide or name it."),
    (Go::OwnBody, "Parts that fit", "Only the kinds of parts this body has now, and only those made for a man or a woman, whichever you are."),
    (Go::BodyAll, "All body parts", "Every body part in the game. Parts made for another body may look wrong or not show."),
];
const NPC_ROWS: Branch = &[
    (Go::Random, "Random", "Become anyone: a random person, animal or other model."),
    (Go::People, "People", "All people: story characters, people in the streets, workers, gangs."),
    (Go::Animals, "Animals", "All animals. Not all of them can move well on land."),
    (Go::Others, "Other", "Models that are neither sorted people nor animals."),
    (Go::OwnSet, "Next outfit", "Puts on the next complete outfit the game has for this character."),
    (Go::Me, "Back to my character", "Turns you back into your own character."),
];
const SETTINGS_ROWS: Branch = &[
    (Go::TogglePreview, "Preview before wearing", "On: you try things on first, and they go away unless you keep them. Off: a choice is worn at once."),
    (Go::ToggleShop, "Wardrobe screen", "On: pieces are chosen on a screen like the game's wardrobe, with a camera. Off: in plain lists."),
    (Go::ToggleCamera, "Camera in the menu", "On: while the menu is open, the camera stands in front of the character, who waits. Ins / Del turn, Home / End zoom."),
    (Go::ToggleMine, "Only this character's clothes", "On: the lists leave out clothes made for the other main character. Off: they show both."),
    (Go::ToggleReplace, "Replace the same place", "On: a new hat takes the old hat off. Off: pieces are worn on top of each other and may overlap."),
    (Go::Rescan, "Debug: rescan NPC clothes", "Not needed to play. Looks for NPC clothes again after a game update. It explains itself and asks first; choose it again to stop."),
];

fn branch(page: u32) -> Option<Branch> {
    Some(match page {
        MAIN => MAIN_ROWS,
        CLOTHES => CLOTHES_ROWS,
        BODY_MENU => BODY_ROWS,
        NPC => NPC_ROWS,
        SETTINGS => SETTINGS_ROWS,
        _ => return None,
    })
}

/// Between the steps of where a piece is listed ("Tattoos / Arms / Lower / Left").
const SEP: &str = " / ";
/// What comes last in a list.
const LAST: &[&str] = &["Special", "Other", "Unnamed"];
/// Top sections that are accessories.
const ACCESSORIES: &[&str] = &["Headwear", "Eyewear", "Face wear", "Hands", "Jewelry", "Bags", "Belts", "Gear", "Extras"];

/// The top section for a kind of clothes.
fn top_section(slot: Slot) -> &'static str {
    use Slot::*;
    match slot {
        Top | BaseTop => "Tops",
        Jacket => "Outerwear",
        Armor => "Armor",
        Bottom | BaseBottom => "Bottoms",
        Full => "Full outfits",
        Bra | Undies | Socks => "Underwear",
        Feet => "Footwear",
        Head | Ears => "Headwear",
        Eyes => "Eyewear",
        Mask => "Face wear",
        Hands | Nails => "Hands",
        Wrist | Watch | Neck | Rings | Piercing => "Jewelry",
        Other | Body => "Extras",
    }
}

/// The last step of a place.
fn leaf(place: &str) -> &str {
    place.rsplit(SEP).next().unwrap_or(place)
}

/// What a piece without a name is called: its place without the top section.
fn place_name(place: &str) -> String {
    let words: Vec<String> = place
        .split(SEP)
        .enumerate()
        .filter(|(i, _)| *i > 0 || !place.contains(SEP))
        .map(|(i, w)| if i > 1 { w.to_lowercase() } else { w.to_string() })
        .collect();
    words.join(" ")
}

/// The rank of a style among the words for a piece (see `words.rs`).
const STYLE: u8 = 4;

fn capital_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// One of a kind: "T-shirts" -> "T-shirt".
fn single(s: &str) -> String {
    const PAIRS: &[&str] = &[
        "Pants", "Shorts", "Glasses", "Sunglasses", "Goggles", "Headphones", "Leggings & tights", "Shoes", "Boots", "Gloves",
        "Socks", "Base layer tops", "Suspenders", "Grills", "Eyes", "Teeth", "Nails", "Fingernails", "Toenails",
    ];
    if PAIRS.contains(&s) {
        return s.to_string();
    }
    match s {
        "Dresses" => "Dress".into(),
        "Watches" => "Watch".into(),
        "Patches" => "Patch".into(),
        "Eyelashes" => "Eyelashes".into(),
        s => s.strip_suffix('s').filter(|t| !t.ends_with('s') && !t.ends_with('u')).unwrap_or(s).to_string(),
    }
}

/// What a piece without a name is called: what the game says about it, and what it is.
fn look_name(look: &[u32], place: &str) -> String {
    let mut w: Vec<(u8, &str)> = look.iter().filter_map(|h| words::find(*h)).collect();
    w.sort_by_key(|w| w.0);
    w.dedup();
    // The style is a step of the place already.
    let steps: Vec<&str> = place.split(SEP).collect();
    let style = w.iter().find(|w| w.0 == STYLE).map(|w| capital_first(w.1));
    let what = match style {
        Some(s) if steps.len() > 2 && steps[steps.len() - 1] == s => {
            format!("{} {}", s.to_lowercase(), low(&single(steps[steps.len() - 2])))
        }
        _ if steps.len() == 2 => low(&single(steps[1])),
        _ => low(&place_name(place)),
    };
    let mut out = String::new();
    for (_, t) in w.iter().filter(|w| w.0 < STYLE) {
        out += t;
        out.push(' ');
    }
    capital_first(&(out + &what))
}

/// A label with its number apart, to sort 2 before 10.
fn numbered(label: &str) -> (&str, usize) {
    label.rsplit_once(' ').and_then(|(l, n)| Some((l, n.parse().ok()?))).unwrap_or((label, 0))
}

/// Lower case, but "T-shirt" and the like keep their first letter.
fn low(s: &str) -> String {
    if s.chars().nth(1) == Some('-') {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

/// Whether a piece listed at `at` is under `place`.
fn under(at: &str, place: &str) -> bool {
    place.is_empty() || at.strip_prefix(place).is_some_and(|r| r.is_empty() || r.starts_with(SEP))
}

/// How long a piece's clothing set may take to load.
const SET_LOAD_MS: u64 = 12_000;
/// How long an NPC's model may take to load.
const NPC_LOAD_MS: u64 = 12_000;
/// How long an outfit may take to stream in.
const STREAM_MS: u64 = 10_000;
/// The longest wait for a change to show before the next one.
const SHOW_MS: u64 = 500;
/// How long the game may use an outfit after it was put on.
/// The list is read again at most this often.
const READ_MS: u64 = 300_000;
/// Own sets kept for characters other than the player.
const OTHER_SETS: usize = 24;
/// Sets kept although nothing worn needs them.
const SPARE_SETS: usize = 24;
const FREE_MS: u64 = 2_000;
/// Kinds of naked body parts, by the game's names: bodygenitals, bodygenitals2, bodynipples,
/// bodynipples2, genitalhair, genitalhaircolor, and the skin of nipples.
const NAKED: [u32; 7] = [0x2A7A_13A4, 0xC8BC_4E01, 0x560B_FB65, 0xDC6B_933B, 0x8C8F_5410, 0xCEAA_17C8, 0x0458_B227];
const SETTLE_MS: u64 = 4_000;
const CATALOG_FILE: &str = "catalog.txt";
const LABEL_FILE: &str = "custom_names.txt";
/// How long "Show me where it is" hides a piece.
const FLASH_MS: u64 = 2500;
const UNNAMED: &str = "Unnamed";
const UNNAMED_BODY: &str = "Unnamed";

/// Not part of a change of clothes: hair, body, nails, piercings.
fn is_body(s: Slot) -> bool {
    matches!(s, Slot::Body | Slot::Nails | Slot::Piercing)
}

fn who_of(name: &str) -> Who {
    if name.split('_').any(|p| p == "MR1") {
        Who::Man
    } else if name.split('_').any(|p| p == "FR1") {
        Who::Woman
    } else {
        Who::Anyone
    }
}

fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() && !matches!(c, '|' | '"' | '\\')).collect();
    s.trim().chars().take(40).collect()
}

fn hex(s: &str) -> Option<u32> {
    let s = s.trim();
    u32::from_str_radix(s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).unwrap_or(s), 16).ok()
}

/// `name|model|HASH:STYLE,HASH:STYLE`.
fn parse_preset(line: &str, launcher: bool) -> Option<Preset> {
    let mut p = line.trim().splitn(3, '|');
    let (name, model, list) = (clean_name(p.next()?), p.next()?, p.next()?);
    let model = u64::from_str_radix(model.trim(), 16).ok()?;
    let items: Vec<Item> = list
        .split(',')
        .filter_map(|i| {
            let (h, v) = i.split_once(':')?;
            Some(Item { hash: hex(h)?, variant: hex(v)? })
        })
        .collect();
    let npc = list.split(',').any(|i| i.trim() == "NPC");
    (!name.is_empty() && (npc || !items.is_empty())).then_some(Preset { name, model, items, launcher, npc })
}

fn format_preset(p: &Preset) -> String {
    let items: Vec<String> = p.items.iter().map(|i| format!("{:08X}:{:08X}", i.hash, i.variant)).collect();
    let npc = if p.npc { ",NPC" } else { "" };
    format!("{}|{:016X}|{}{npc}", p.name, p.model, items.join(","))
}

impl Wardrobe {
    /// Reads the list again if the game's has changed (pieces come and go with characters) or
    /// `force`. Not during a preview, which refers to the list.
    fn refresh(&mut self, g: &Game<'_>, force: bool) {
        if self.preview.is_some() || self.pieces.is_empty() {
            if force {
                // Read it when the menu opens next.
                self.listed = 0;
            }
            return;
        }
        // Sets that were loaded or let go change the count: that alone is no reason to read it all.
        if !force && (g.now_ms() < self.read_at + READ_MS || catalog::count().is_none_or(|n| n == self.listed)) {
            return;
        }
        self.read_at = g.now_ms();
        let old = core::mem::take(&mut self.pieces);
        if let Err(why) = self.load(g) {
            viper::log!("appearance: list not read again: {why}");
            self.pieces = old;
        }
    }

    /// `KIND|name|clothes or body` lines.
    fn read_labels(&mut self, g: &Game<'_>) {
        self.labels.clear();
        let Ok(text) = g.read_mod_text(LABEL_FILE) else { return };
        self.labels.extend(text
            .lines()
            .filter_map(|l| {
                let mut p = l.trim().splitn(3, '|');
                let (kind, name, what) = (hex(p.next()?)?, clean_name(p.next()?), p.next()?);
                Some((kind, (name, what == "clothes")))
            }));
    }

    fn write_labels(&self, g: &Game<'_>) -> Result<()> {
        let mut out = String::new();
        for (k, (name, clothes)) in &self.labels {
            out += &format!("{k:08X}|{name}|{}\n", if *clothes { "clothes" } else { "body" });
        }
        g.write_mod_file(LABEL_FILE, out.as_bytes())
    }

    /// Reads the game's clothing list once. `Err` is a message for the player.
    fn load(&mut self, g: &Game<'_>) -> Result<(), &'static str> {
        if !self.pieces.is_empty() {
            return Ok(());
        }
        self.read_labels(g);
        let listed = catalog::count().unwrap_or(0);
        let mut found = catalog::read()?;
        if found.pieces.is_empty() {
            return Err("no clothing names are loaded yet");
        }
        // Pieces the game doesn't list now, but a set it can load has.
        let cache = self.cache.take().unwrap_or_else(|| sets::Cache::read(g));
        let live: BTreeSet<u32> = found.pieces.iter().chain(&found.unnamed).map(|p| p.hash).collect();
        let more: Vec<catalog::Raw> =
            cache.pieces.values().filter(|c| !live.contains(&c.1.hash)).map(|c| c.1.clone().own_styles()).collect();
        let from_cache = more.len();
        found.unnamed.extend(more);
        found.unnamed.retain(catalog::Raw::shows);
        let kind_names = found.kind_names;
        self.pieces = found.pieces.into_iter().map(|r| { let k = kind_names.get(&r.kind); piece(g, r, k) }).collect();
        let named = self.pieces.len();
        self.pieces.extend(found.unnamed.into_iter().map(|r| {
            let kind_name = kind_names.get(&r.kind);
            let words: Vec<&str> = kind_name.map(|k| k.split('_').collect()).unwrap_or_default();
            let (kind, slot) = match words.iter().map(|w| classify(w)).find(|c| c.0 != OTHER) {
                _ if r.body => (UNNAMED_BODY, Slot::Body),
                Some((kind, slot, _)) => (kind, slot),
                None => (UNNAMED, Slot::Other),
            };
            let what = words.iter().map(|w| capital(w)).collect::<Vec<_>>().join(" ");
            let label = if what.is_empty() { format!("Unnamed {:08X}", r.hash) } else { format!("{what} {:08X}", r.hash) };
            Piece {
                hash: r.hash,
                haystack: format!("{label} {kind} {:08x}", r.hash).to_lowercase(),
                label,
                raw: String::new(),
                kind,
                kind_hash: r.kind,
                slot,
                ty: format!("{:08X}", r.kind),
                who: Who::Anyone,
                variants: r.variants,
                look: r.look,
                body: r.body,
                source: None,
            }
        }));
        for p in self.pieces.iter_mut() {
            p.source = cache.pieces.get(&p.hash).map(|c| c.0);
        }
        viper::log!("appearance: {from_cache} more pieces from {} collected sets", cache.sources.len());
        self.cache = Some(cache);
        let body = self.pieces.iter().filter(|p| p.body).count();
        viper::log!("appearance: {body} pieces are hair, skin or body parts; {} kinds", kind_names.len());
        self.name_unnamed();
        self.pieces.sort_by(|a, b| (a.kind, numbered(&a.label), &a.raw).cmp(&(b.kind, numbered(&b.label), &b.raw)));
        self.by_hash = self.pieces.iter().enumerate().map(|(i, p)| (p.hash, i)).collect();
        self.variant_names = found.variant_names;
        self.sets = found
            .outfits
            .into_iter()
            .map(|o| {
                let label = if o.name.is_empty() {
                    format!("~ Outfit {:08X}", o.hash)
                } else {
                    let words: Vec<String> = o.name.split('_').map(capital).collect();
                    game_name(g, o.hash).unwrap_or_else(|| words.join(" "))
                };
                let haystack = format!("{label} {} {:08x}", o.name, o.hash).to_lowercase();
                Set { hash: o.hash, who: who_of(&o.name), label, raw: o.name, haystack, items: o.items }
            })
            .collect();
        self.sets.sort_by(|a, b| a.label.cmp(&b.label));
        viper::log!("appearance: {named} named pieces, {} without a name, {} outfits", self.pieces.len() - named, self.sets.len());
        self.listed = listed;
        self.export(g);
        self.make_custom_tree(g);
        Ok(())
    }

    /// Sorts pieces without a name by what the named pieces of the same kind are: the game keeps a
    /// kind for each piece but no name for it. Body parts get a section each ("Body: Hair").
    fn name_unnamed(&mut self) {
        // Per kind: how often each section and each name word appears among named pieces.
        let mut sections: BTreeMap<u32, BTreeMap<(&'static str, u8), usize>> = BTreeMap::new();
        let mut names_of: BTreeMap<u32, Vec<String>> = BTreeMap::new();
        for p in self.pieces.iter().filter(|p| !p.raw.is_empty()) {
            if !p.body && p.kind != OTHER && p.kind != BODY {
                *sections.entry(p.kind_hash).or_default().entry((p.kind, p.slot as u8)).or_default() += 1;
            }
            if p.body {
                names_of.entry(p.kind_hash).or_default().push(p.raw.clone());
            }
        }
        let slots: BTreeMap<u8, Slot> = KINDS.iter().map(|k| (k.2 as u8, k.2)).collect();
        // Section names live as long as the mod (a few dozen); kinds with the same name share one.
        let mut sections_made: BTreeMap<String, &'static str> = BTreeMap::new();
        let mut unknown: BTreeSet<u32> = BTreeSet::new();
        for p in self.pieces.iter_mut() {
            let label = self.labels.get(&p.kind_hash);
            let custom = label.map(|l| l.0.as_str()).filter(|n| !n.is_empty());
            let found = kinds::find(p.kind_hash);
            let mut place = String::new();
            if p.body && label.is_some_and(|l| l.1) {
                p.body = false;
                p.slot = Slot::Other;
                p.ty = format!("{:08X}", p.kind_hash);
                place = format!("Extras{SEP}{}", custom.unwrap_or("Moved from the body"));
            } else if p.body {
                if let Some((_, at)) = found.filter(|f| !f.1.is_empty()) {
                    place = at.to_string();
                } else if let Some(words) =
                    names_of.get(&p.kind_hash).and_then(|n| section_name(&n.iter().map(String::as_str).collect::<Vec<_>>()))
                {
                    place = match words.split_once(' ') {
                        Some(("Tattoo", rest)) => format!("Tattoos{SEP}Other places{SEP}{rest}"),
                        Some(("Makeup", rest)) => format!("Makeup{SEP}Other{SEP}{rest}"),
                        _ => format!("Other{SEP}{words}"),
                    };
                }
            } else {
                if p.raw.is_empty() {
                    if let Some((game, at)) = found {
                        let (kind, slot, _) = classify(&game.to_uppercase());
                        if at.starts_with("Special") {
                            p.slot = Slot::Other;
                        } else if kind != OTHER {
                            (p.kind, p.slot) = (kind, slot);
                        } else {
                            p.slot = match at.split(SEP).next() {
                                Some("Outerwear") => Slot::Jacket,
                                Some("Full outfits") => Slot::Full,
                                _ => Slot::Other,
                            };
                        }
                        place = at.to_string();
                    } else if let Some((&(kind, slot), _)) =
                        sections.get(&p.kind_hash).and_then(|m| m.iter().max_by_key(|(_, n)| **n))
                    {
                        p.kind = kind;
                        p.slot = slots.get(&slot).copied().unwrap_or(Slot::Other);
                    }
                } else if p.kind == OTHER {
                    if let Some((_, at)) = found {
                        place = at.to_string();
                    }
                }
                if place.is_empty() && p.kind == OTHER {
                    let what = capital(&p.ty);
                    place = if what.is_empty() { OTHER.to_string() } else { format!("{OTHER}{SEP}{what}") };
                } else if place.is_empty() && p.kind != UNNAMED {
                    place = format!("{}{SEP}{}", top_section(p.slot), p.kind);
                    // "JACKETBOMBER": the game says what kind of jacket it is.
                    let more = if p.raw.starts_with("GARMENT_") {
                        let t = classify(&p.ty).2;
                        words::find(catalog::name_hash(&t)).map_or(t, |w| capital_first(w.1))
                    } else {
                        p.look.iter().filter_map(|h| words::find(*h)).find(|w| w.0 == STYLE).map_or(String::new(), |w| capital_first(w.1))
                    };
                    if more.len() > 1 {
                        place += SEP;
                        place += &more;
                    }
                }
            }
            if place.is_empty() {
                unknown.insert(p.kind_hash);
                place = format!("{UNNAMED}{SEP}Kind {:08X}", p.kind_hash);
            }
            if let Some(c) = custom.filter(|_| p.body || p.raw.is_empty()) {
                // The player's own name, in the same section.
                let top = place.rsplit_once(SEP).map_or(String::new(), |x| x.0.to_string());
                place = if top.is_empty() || top == UNNAMED { format!("Custom{SEP}{c}") } else { format!("{top}{SEP}{c}") };
            }
            p.kind = *sections_made
                .entry(place.clone())
                .or_insert_with(|| alloc::boxed::Box::leak(place.into_boxed_str()));
            if p.raw.is_empty() {
                p.label = look_name(&p.look, p.kind);
                p.haystack = format!("{} {} {} {:08x}", p.label, p.kind, found.map_or("", |f| f.0), p.hash).to_lowercase();
            } else {
                p.haystack = format!("{} {}", p.haystack, p.kind.to_lowercase());
            }
        }
        // Pieces that would be called the same are numbered.
        let mut order: Vec<usize> = (0..self.pieces.len()).filter(|&i| self.pieces[i].raw.is_empty()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.pieces[a], &self.pieces[b]);
            (a.kind, &a.label, a.hash).cmp(&(b.kind, &b.label, b.hash))
        });
        let mut last: (&str, String, usize) = ("", String::new(), 0);
        for i in order {
            let p = &mut self.pieces[i];
            if (last.0, &last.1) != (p.kind, &p.label) {
                last = (p.kind, p.label.clone(), 0);
            }
            last.2 += 1;
            p.label = format!("{} {}", p.label, last.2);
            p.haystack = format!("{} {}", p.haystack, last.2);
        }
        let unknown = unknown.len();
        viper::log!("appearance: {} sections; {unknown} kinds without a name", sections_made.len());
    }

    /// Writes the named pieces for the editor page in the launcher.
    fn export(&self, g: &Game<'_>) {
        let mut out = String::new();
        for p in self.pieces.iter().filter(|p| !p.body) {
            let styles: Vec<String> = p.variants.iter().map(|v| format!("{v:08X}")).collect();
            let label: String = p.label.chars().filter(|c| *c != '|').collect();
            out += &format!("{:08X}|{}|{}|{label}|{}\n", p.hash, p.kind, p.who.text(), styles.join(","));
        }
        if let Err(e) = g.write_mod_file(CATALOG_FILE, out.as_bytes()) {
            viper::log!("appearance: can't write {CATALOG_FILE}: {e}");
        }
    }

    fn me(&self, g: &Game<'_>) -> Who {
        match self.subject(g).and_then(|p| p.model()) {
            Ok(m) if m == LEAD_MAN => Who::Man,
            Ok(m) if m == LEAD_WOMAN => Who::Woman,
            _ => Who::Anyone,
        }
    }

    fn mine(&self, who: Who, me: Who) -> bool {
        !self.mine_only || me == Who::Anyone || who == Who::Anyone || who == me
    }

    fn fits(&self, p: &Piece, me: Who) -> bool {
        let accessory = p.kind.split(SEP).next().is_some_and(|t| ACCESSORIES.contains(&t));
        let group = match self.group {
            Group::Ids => return true,
            Group::Body => {
                return p.body;
            }
            Group::OwnClothes => return !p.body && self.same_sex(p),
            Group::OwnBody => return p.body && self.own.contains(&p.kind_hash) && self.same_sex(p),
            Group::All => !p.body,
            Group::Components => !p.body && !accessory,
            Group::Props => !p.body && accessory,
        };
        group && (self.show_unsorted || p.slot != Slot::Body) && self.mine(p.who, me)
    }

    /// Whether a piece is made for the player's sex, or doesn't say.
    fn same_sex(&self, p: &Piece) -> bool {
        let Some(female) = self.female else { return true };
        match p.who {
            Who::Man => return !female,
            Who::Woman => return female,
            Who::Anyone => {}
        }
        let (m, f) = (p.look.contains(&words::MALE), p.look.contains(&words::FEMALE));
        m == f || f == female
    }

    fn code(&self, hash: u32, raw: &str) -> String {
        if self.show_codes && !raw.is_empty() {
            format!("ID {hash:08X}  {raw}")
        } else {
            format!("ID {hash:08X}")
        }
    }

    // --- Pages -------------------------------------------------------------------------------

    fn branch_page(&self, id: u32, name: &str) -> Page {
        let rows = branch(id)
            .unwrap_or_default()
            .iter()
            .map(|&(go, label, what)| {
                let row = match go {
                    Go::TogglePreview => Row::toggle(label, self.preview_on),
                    Go::ToggleShop => Row::toggle(label, self.shop_on),
                    Go::ToggleCamera => Row::toggle(label, self.camera_on),
                    Go::ToggleMine => Row::toggle(label, self.mine_only),
                    Go::ToggleReplace => Row::toggle(label, self.replace),
                    Go::Back | Go::OwnSet | Go::Me | Go::Random | Go::Rescan => Row::action(label),
                    Go::Sets => Row::submenu(label).detail(format!("{}", self.sets.len())),
                    _ => Row::submenu(label),
                };
                match go {
                    Go::Me if self.other.is_some() => {
                        Row::action("Bring them back").description("Undoes a replacement: this person is who they were before.")
                    }
                    Go::Npc if self.other.is_some() => row.description("Replace this person with any person or animal in the game."),
                    _ => row.description(what),
                }
            })
            .collect();
        page(id, name, rows)
    }

    fn go(&mut self, g: &Game<'_>, menu: &mut Menu, go: Go, on: bool) -> Result<()> {
        match go {
            Go::Presets => {
                let p = self.folder_page(g, "", 0);
                menu.push(p);
            }
            Go::Npc => menu.push(self.branch_page(NPC, "NPC")),
            Go::Clothes => menu.push(self.branch_page(CLOTHES, "Clothes")),
            Go::Body => menu.push(self.branch_page(BODY_MENU, "Body editor")),
            Go::Settings => menu.push(self.branch_page(SETTINGS, "Settings")),
            Go::Test => self.test_pieces(g)?,
            Go::Custom => {
                let p = self.custom_page(g, "", 0);
                menu.push(p);
            }
            Go::Back => self.put_back(g)?,
            Go::Worn => menu.push(page(WORN, "Wearing now", self.worn_rows(g)?)),
            Go::BodyWorn => {
                self.worn_rows(g)?;
                menu.push(page(BODY_EDITOR, "This body", self.body_rows()));
            }
            Go::OwnClothes | Go::OwnBody => {
                self.find_own(g)?;
                let group = if go == Go::OwnClothes { Group::OwnClothes } else { Group::OwnBody };
                let name = if go == Go::OwnClothes { "Clothes" } else { "Parts" };
                menu.push(self.tree_page(g, group, "", 0, name));
            }
            Go::Components => menu.push(self.tree_page(g, Group::Components, "", 0, "Clothing")),
            Go::Props => menu.push(self.tree_page(g, Group::Props, "", 0, "Accessories")),
            Go::Sets => menu.push(page(SETS, "Outfits", self.set_rows(g, "")).with_search()),
            Go::OwnSet => {
                self.npc_set += 1;
                self.wear_own_set(g)?;
            }
            Go::All => {
                (self.kind, self.group) = (None, Group::All);
                menu.push(page(LIST, "Everything", self.list_rows(g, "")).with_search());
            }
            Go::Ids => {
                let rows = alloc::vec![
                    Row::action("Type an ID...").description("Closes the menu and asks for an ID (8 letters and digits), an ID and a style, or a name from the game's files."),
                    Row::submenu("Browse all IDs").detail(format!("{}", self.pieces.len())).description("Every piece of clothing and every body part, sorted by ID."),
                ];
                menu.push(page(IDS, "By ID", rows));
            }
            Go::BodyAll => menu.push(self.tree_page(g, Group::Body, "", 0, "Body parts")),
            Go::Random => {
                self.list_npcs(g);
                let all = (0..self.npcs.len()).collect();
                self.become_random(g, all)?;
            }
            Go::People | Go::Animals | Go::Others => {
                self.npc_group = match go {
                    Go::People => 0,
                    Go::Animals => 1,
                    _ => 2,
                };
                self.list_npcs(g);
                let mut count: BTreeMap<&'static str, usize> = BTreeMap::new();
                for n in self.npcs.iter().filter(|n| n.2 == self.npc_group) {
                    *count.entry(n.3).or_default() += 1;
                }
                self.npc_sections = count.keys().copied().collect();
                let random = Row::action("Random").description("Become a random one from all the sections below.");
                let rows = core::iter::once(random)
                    .chain(count.iter().map(|(k, n)| Row::submenu(*k).detail(format!("{n}")).description(about::npcs(k))))
                    .collect();
                menu.push(page(NPC_SECTIONS, "NPC", rows));
            }
            Go::Me if self.other.is_some() => self.bring_back(g)?,
            Go::Me => {
                self.npc_job += 1;
                self.leave_previews(g);
                g.restore_player_model()?;
                self.release_npc();
                say(g, "You are yourself again");
            }
            Go::Rescan => {
                let slot = self.scan.clone();
                menu.close();
                if slot.borrow().is_some() {
                    // Stopping needs no go-ahead.
                    sets::toggle(&slot, &self.window, g)?;
                } else {
                    let window = self.window.clone();
                    window::confirm(g, &self.window, "Rescan", RESCAN_TEXT, move |g, yes| {
                        if yes { sets::toggle(&slot, &window, g) } else { Ok(()) }
                    })?;
                }
            }
            Go::TogglePreview => self.preview_on = on,
            Go::ToggleShop => self.shop_on = on,
            Go::ToggleCamera => {
                self.camera_on = on;
                self.rest_camera(g);
            }
            Go::ToggleMine => self.mine_only = on,
            Go::ToggleReplace => self.replace = on,
        }
        Ok(())
    }

    // --- NPCs --------------------------------------------------------------------------------

    /// Every NPC model, once: those with a known name, then the rest by how many sets they have.
    fn list_npcs(&mut self, g: &Game<'_>) {
        if !self.npcs.is_empty() {
            return;
        }
        let names: BTreeMap<u64, usize> = npcs::NPCS.iter().enumerate().map(|(i, n)| (n.0, i)).collect();
        for m in g.ped_models() {
            let entry = match names.get(&m.hash()) {
                Some(&i) => {
                    let (_, name, group, section, label) = npcs::NPCS[i];
                    (m, format!("{label}|{name}"), group, section)
                }
                None => (m, format!("Model {:016X}|", m.hash()), 2, "Unnamed: other"),
            };
            self.npcs.push(entry);
        }
        self.npcs.sort_by(|a, b| (a.3, &a.1).cmp(&(b.3, &b.1)));
    }

    fn npc_rows(&mut self, query: &str) -> Vec<Row> {
        self.npcs_shown = (0..self.npcs.len())
            .filter(|&i| {
                let n = &self.npcs[i];
                n.2 == self.npc_group && n.3 == self.npc_section && matches(&n.1.to_lowercase(), query)
            })
            .collect();
        let random = Row::action("Random").description("Become a random one from this list. With a search: from what it found.");
        (!self.npcs_shown.is_empty())
            .then_some(random)
            .into_iter()
            .chain(self.npcs_shown.iter().map(|&i| {
                let (m, text, ..) = &self.npcs[i];
                let (label, name) = text.split_once('|').unwrap_or((text.as_str(), ""));
                Row::action(label).description(format!("Become this character. Game name: {}  ID {:016X}", if name.is_empty() { "unknown" } else { name }, m.hash()))
            }))
            .collect()
    }

    fn leave_previews(&mut self, g: &Game<'_>) {
        if self.shop.take().is_some() {
            self.screen.hide(g);
            self.rest_camera(g);
        }
        self.forget_next(g);
        self.preview = None;
    }

    fn release_npc(&mut self) {
        if let Some(w) = self.npc_hold.take() {
            sets::stop(w);
        }
    }

    /// Turns the player into one of these NPCs, not the one they are now.
    fn become_random(&mut self, g: &Game<'_>, from: Vec<usize>) -> Result<()> {
        let now = self.subject(g)?.model()?;
        let from: Vec<Model> = from.into_iter().map(|i| self.npcs[i].0).filter(|m| m.hash() != now.hash()).collect();
        if from.is_empty() {
            say(g, "There is nobody else to choose");
            return Ok(());
        }
        // SplitMix64, stirred with the time of the press.
        self.random = self.random.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ g.now_ms();
        let mut x = self.random;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        self.become_npc(g, from[(x % from.len() as u64) as usize], None)
    }

    /// Turns the player into `model`, then wears `then`, or the model's own clothes.
    fn become_npc(&mut self, g: &Game<'_>, model: Model, then: Option<Preset>) -> Result<()> {
        if self.other.is_some() {
            return self.become_other(g, model, then.map_or(Vec::new(), |p| p.items));
        }
        if g.player()?.vehicle()?.is_some() {
            say(g, "Get out of the vehicle first");
            return Ok(());
        }
        self.leave_previews(g);
        say(g, "Loading the NPC...");
        let this = self.this.clone();
        let until = g.now_ms() + NPC_LOAD_MS;
        let mut then = Some(then);
        self.npc_job += 1;
        let id = self.npc_job;
        g.every(150, move |g| {
            if this.upgrade().is_none_or(|w| w.try_borrow().is_ok_and(|w| w.npc_job != id)) {
                return Ok(Flow::Stop);
            }
            match g.set_player_model(model) {
                Ok(()) => {}
                Err(Error::ModelStreaming) if g.now_ms() < until => return Ok(Flow::Continue),
                Err(e) => {
                    say(g, &format!("Can't become this NPC: {e}"));
                    return Ok(Flow::Stop);
                }
            }
            let (this, then) = (this.clone(), then.take().flatten());
            let mut then = Some(then);
            g.after(500, move |g| {
                let Some(this) = this.upgrade() else { return Ok(()) };
                let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
                w.npc_arrived(g, then.take().flatten())
            });
            Ok(Flow::Stop)
        });
        Ok(())
    }

    /// The player is an NPC now, whoever the menu is open for.
    fn npc_arrived(&mut self, g: &Game<'_>, then: Option<Preset>) -> Result<()> {
        let other = self.other.take();
        let r = self.arrived(g, then);
        self.other = other;
        r
    }

    fn arrived(&mut self, g: &Game<'_>, then: Option<Preset>) -> Result<()> {
        (self.last, self.npc_set) = (None, 0);
        let (who, now) = self.current(g)?;
        if let Some(p) = then.filter(|p| !p.items.is_empty()) {
            self.change(g, who, &now, p.items, format!("Wearing preset: {}", p.name));
            return Ok(());
        }
        // NPCs made by VIper come without clothes.
        if now.is_empty() {
            self.wear_own_set(g)?;
        }
        say(g, "You are this NPC now");
        Ok(())
    }

    /// Wears a whole set of the current model.
    fn wear_own_set(&mut self, g: &Game<'_>) -> Result<()> {
        let me = self.subject(g)?;
        let (model, who) = (me.model()?, me.entity().handle()?);
        let list = sets::sets_of(model);
        if list.is_empty() {
            say(g, "This model has no clothing sets");
            return Ok(());
        }
        self.leave_previews(g);
        let (_, old) = self.current(g)?;
        if !old.is_empty() {
            self.remember(who, &old);
        }
        let i = self.npc_set % list.len();
        let source = sets::Source { model, set: list[i] };
        let Some(word) = sets::start(source) else {
            say(g, "The game refused this set");
            return Ok(());
        };
        let before = if self.other.is_some() {
            self.other_sets.push(word);
            (self.other_sets.len() > OTHER_SETS).then(|| self.other_sets.remove(0))
        } else {
            self.npc_hold.replace(word)
        };
        let n = list.len();
        let this = self.this.clone();
        g.when(SET_LOAD_MS, move |_| sets::ready(word), move |g, ok| {
            if ok && sets::dress(who, source) {
                say(g, &format!("Outfit {} of {n}", i + 1));
            } else {
                say(g, "This outfit didn't load");
            }
            if let Some(w) = this.upgrade() {
                if let Ok(mut w) = w.try_borrow_mut() {
                    w.last = None;
                }
            }
            // The old set may still be in use while the character changes.
            if let Some(old) = before {
                g.after(SETTLE_MS, move |_| {
                    sets::stop(old);
                    Ok(())
                });
            }
            Ok(())
        });
        Ok(())
    }

    /// The kinds of parts the current body has, and whether it is a woman's.
    fn find_own(&mut self, g: &Game<'_>) -> Result<()> {
        let (_, items) = self.current(g)?;
        self.own = items.iter().filter_map(|i| self.by_hash.get(&i.hash)).map(|&k| self.pieces[k].kind_hash).collect();
        self.female = self.subject(g)?.model().ok().and_then(|m| catalog::is_female(sets::archetype_of(m)));
        Ok(())
    }

    /// The sections right under `place`.
    fn tree_page(&mut self, g: &Game<'_>, group: Group, place: &str, level: usize, name: &str) -> Page {
        self.group = group;
        let me = self.me(g);
        let mut count: BTreeMap<(bool, &'static str), (usize, bool)> = BTreeMap::new();
        let (mut all, mut own) = (0, 0);
        for p in self.pieces.iter().filter(|p| under(p.kind, place) && self.fits(p, me)) {
            all += 1;
            let rest = if place.is_empty() { p.kind } else { p.kind[place.len()..].trim_start_matches(SEP) };
            if rest.is_empty() {
                own += 1;
                continue;
            }
            let (step, deeper) = rest.split_once(SEP).map_or((rest, false), |x| (x.0, true));
            let c = count.entry((LAST.contains(&step), step)).or_default();
            c.0 += 1;
            c.1 |= deeper;
        }
        let mut rows = Vec::new();
        let mut to = Vec::new();
        if all > 0 && count.len() + usize::from(own > 0) > 1 {
            rows.push(Row::submenu("All").detail(format!("{all}")).description("Everything in this section in one list. Type to search by name, color or ID."));
            to.push(Branching::List(place.to_string(), false));
        }
        for ((_, step), (n, deeper)) in count {
            let next = if place.is_empty() { step.to_string() } else { format!("{place}{SEP}{step}") };
            rows.push(Row::submenu(step).detail(format!("{n}")).description(about::section(&next)));
            to.push(if deeper { Branching::Section(next) } else { Branching::List(next, false) });
        }
        if own > 0 {
            rows.push(Row::submenu("No type").detail(format!("{own}")).description("Pieces of this kind whose type the game doesn't say."));
            to.push(Branching::List(place.to_string(), true));
        }
        if rows.is_empty() {
            rows.push(Row::action("Nothing here").description("No piece matches. Settings may hide some."));
        }
        self.tree.truncate(level);
        self.tree.push(Node { group, rows: to });
        page(TREE + level as u32, name, rows)
    }

    fn tree_event(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, row: usize) {
        let Some(node) = self.tree.get(level) else { return };
        let group = node.group;
        match node.rows.get(row) {
            Some(Branching::Section(place)) => {
                let place = place.clone();
                let p = self.tree_page(g, group, &place, level + 1, leaf(&place));
                menu.push(p);
            }
            Some(Branching::List(place, exact)) => {
                (self.group, self.exact) = (group, *exact);
                let name = if place.is_empty() { "All".to_string() } else { leaf(place).to_string() };
                let place = place.clone();
                self.kind = Some(place.clone());
                let rows = self.list_rows(g, "");
                if self.shop_on && self.preview_on && !self.shown.is_empty() && !self.screen.failed() {
                    let list: Vec<Choice> = self.shown.iter().map(|&i| Choice::Piece(i, 0)).collect();
                    if let Err(e) = self.open_shop(g, menu, list, None, &place, Vec::new()) {
                        say(g, &format!("Can't do this: {e}"));
                    }
                } else {
                    menu.push(page(LIST, name, rows).with_search());
                }
            }
            None => {}
        }
    }

    fn list_rows(&mut self, g: &Game<'_>, query: &str) -> Vec<Row> {
        let me = self.me(g);
        self.shown = (0..self.pieces.len())
            .filter(|&i| {
                let p = &self.pieces[i];
                self.kind.as_ref().is_none_or(|k| if self.exact { k == p.kind } else { under(p.kind, k) })
                    && self.fits(p, me) && matches(&p.haystack, query)
            })
            .collect();
        if self.group == Group::Ids {
            let pieces = &self.pieces;
            self.shown.sort_by_key(|&i| pieces[i].hash);
        }
        self.shown
            .iter()
            .map(|&i| {
                let p = &self.pieces[i];
                let n = p.variants.len();
                let label = if self.group == Group::Ids { format!("{:08X}  {}", p.hash, p.label) } else { p.label.clone() };
                let row = if n > 1 { Row::submenu(label) } else { Row::action(label) };
                let row = if p.body { row.description("Part of the body: taking it off removes part of the character.") } else { row };
                let detail = if n > 1 { format!("{} {n} styles", p.who.text()) } else { p.who.text().to_string() };
                let code = self.code(p.hash, &p.raw);
                let row = row.detail(detail.trim());
                if row.description.is_empty() { row.description(code) } else { row }
            })
            .collect()
    }

    fn style_name(&self, g: &Game<'_>, p: &Piece, i: usize) -> String {
        let v = p.variants[i];
        g.text(v)
            .filter(|s| drawable(s))
            .or_else(|| self.variant_names.get(&v).map(|s| capital(&s.replace('_', " "))))
            .unwrap_or_else(|| format!("Style {}", i + 1))
    }

    fn styles_page(&self, g: &Game<'_>) -> Page {
        let p = &self.pieces[self.styles_of];
        let rows = (0..p.variants.len())
            .map(|i| {
                let row = Row::action(self.style_name(g, p, i)).description(format!("ID {:08X} {:08X}", p.hash, p.variants[i]));
                if i == 0 {
                    row.detail("default")
                } else {
                    row
                }
            })
            .collect();
        page(STYLES, p.label.clone(), rows)
    }

    fn set_rows(&mut self, g: &Game<'_>, query: &str) -> Vec<Row> {
        let me = self.me(g);
        self.sets_shown = (0..self.sets.len())
            .filter(|&i| matches(&self.sets[i].haystack, query) && self.mine(self.sets[i].who, me))
            .collect();
        self.sets_shown
            .iter()
            .map(|&i| {
                let s = &self.sets[i];
                Row::action(s.label.clone())
                    .detail(format!("{} pieces", s.items.len()))
                    .description(self.code(s.hash, &s.raw))
            })
            .collect()
    }

    fn worn_rows(&mut self, g: &Game<'_>) -> Result<Vec<Row>> {
        let (_, mut worn) = self.current(g)?;
        if worn.iter().any(|i| !self.by_hash.contains_key(&i.hash)) {
            self.refresh(g, true);
        }
        for i in &worn {
            match self.by_hash.get(&i.hash).map(|&k| &self.pieces[k]) {
                Some(p) => viper::log!("worn: {:08X} kind {:08X} body={} {} {}", i.hash, p.kind_hash, p.body, p.kind, p.label),
                None => viper::log!("worn: {:08X} is not in the game's list", i.hash),
            }
        }
        // Clothes here; hair, skin, body parts and anything unknown go to the body editor.
        let by_hash = &self.by_hash;
        let pieces = &self.pieces;
        let is_clothes = |i: &Item| by_hash.get(&i.hash).is_some_and(|&k| !pieces[k].body);
        self.body_items = worn.iter().copied().filter(|i| !is_clothes(i)).collect();
        worn.retain(is_clothes);
        self.worn = worn;
        Ok(self
            .worn
            .iter()
            .map(|i| {
                let p = &self.pieces[self.by_hash[&i.hash]];
                Row::action(p.label.clone())
                    .detail(leaf(p.kind))
                    .description(format!("Take it off. ID {:08X} {:08X}", i.hash, i.variant))
            })
            .chain(core::iter::once(
                Row::submenu("Body editor")
                    .detail(format!("{} parts", self.body_items.len()))
                    .description("Opens the body editor, the same one as in the main menu: hair, skin, shape and the rest."),
            ))
            .collect())
    }

    fn body_label(&self, i: &Item) -> String {
        match self.by_hash.get(&i.hash) {
            Some(&k) => self.pieces[k].label.clone(),
            None => format!("Unknown {:08X}", i.hash),
        }
    }

    fn body_rows(&self) -> Vec<Row> {
        self.body_items
            .iter()
            .map(|i| {
                let kind = self.by_hash.get(&i.hash).map_or("not in the list", |&k| leaf(self.pieces[k].kind));
                Row::submenu(self.body_label(i)).detail(kind).description(format!("ID {:08X} {:08X}", i.hash, i.variant))
            })
            .collect()
    }

    /// Pieces of the same kind as the open one, and where it is among them.
    fn same_kind(&self, item: &Item) -> (Vec<Choice>, usize) {
        let Some(&k) = self.by_hash.get(&item.hash) else { return (Vec::new(), 0) };
        let kind = self.pieces[k].kind_hash;
        let list: Vec<usize> = (0..self.pieces.len()).filter(|&j| self.pieces[j].kind_hash == kind).collect();
        let at = list.iter().position(|&j| j == k).unwrap_or(0);
        (list.into_iter().map(|j| Choice::Piece(j, 0)).collect(), at)
    }

    fn body_piece_page(&self) -> Option<Page> {
        let i = self.body_items.get(self.body_open)?;
        let known = self.by_hash.get(&i.hash).map(|&k| &self.pieces[k]);
        let others = self.same_kind(i).0.len();
        let styles = known.map_or(0, |p| p.variants.len());
        let rows = alloc::vec![
            Row::action("Show me where it is").description("Hides this part for a moment, so you see which one it is."),
            Row::action("Swap for another").detail(format!("{others} of this kind")).description("Goes through all parts of the same kind one by one. Undone unless you keep one."),
            Row::action("Change its style").detail(format!("{styles} styles")).description("Goes through the colors and variants of this same part."),
            Row::action("Hide it").description("Takes this part off for good. It can leave a hole in the body. Put everything back undoes it."),
            Row::action("Set custom name...").description("Your own name for this kind of part, used in all lists. Leave it empty to get the usual name back."),
            Row::action("This is clothes").description("If this is really clothing: moves every piece of this kind from the body to the clothes."),
        ];
        Some(page(BODY_PIECE, self.body_label(i), rows))
    }

    /// Takes the piece off for a moment.
    fn flash(&mut self, g: &Game<'_>, item: Item) -> Result<()> {
        let (who, base) = self.current(g)?;
        self.remember(who, &base);
        self.next_id += 1;
        let id = self.next_id;
        let items = base.iter().copied().filter(|i| i.hash != item.hash).collect();
        self.preview = Some(Preview { who, base, list: Vec::new(), pos: 0, id });
        if let Err(e) = self.dress(g, Job { who, items, what: "Hidden for a moment".into() }) {
            self.preview = None;
            return Err(e);
        }
        let this = self.this.clone();
        g.after(FLASH_MS, move |g| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.preview.as_ref().is_some_and(|p| p.id == id) {
                w.end_preview(g, "Shown again");
            }
            Ok(())
        });
        Ok(())
    }

    /// Asks the player what a kind of body part is.
    fn ask_kind_name(&mut self, g: &Game<'_>, kind: u32) -> Result<()> {
        let old = self.labels.get(&kind).map(|l| l.0.clone()).unwrap_or_default();
        let this = self.this.clone();
        g.ask_text("Custom name", &old, move |g, answer| {
            let (Some(text), Some(this)) = (answer, this.upgrade()) else { return Ok(()) };
            let mut w = this.borrow_mut();
            let name = clean_name(&text);
            w.labels.entry(kind).or_default().0 = name.clone();
            w.write_labels(g)?;
            w.refresh(g, true);
            say(g, if name.is_empty() { "Custom name removed".into() } else { format!("Custom name: {name}") }.as_str());
            Ok(())
        })
    }

    fn body_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(&item) = self.body_items.get(self.body_open) else { return Err(Error::NotFound) };
        let known = self.by_hash.get(&item.hash).copied();
        match (row, known) {
            (0, _) => self.flash(g, item)?,
            (3, _) => {
                let what = format!("Hidden: {}", self.body_label(&item));
                let (who, now) = self.current(g)?;
                let items = now.iter().copied().filter(|i| i.hash != item.hash).collect();
                if self.change(g, who, &now, items, what) {
                    self.body_items.remove(self.body_open);
                    menu.input(Input::Back);
                    let rows = self.body_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            (_, None) => say(g, "The game's list doesn't have this piece"),
            (1 | 2, Some(k)) => {
                let (list, pos) = if row == 1 {
                    self.same_kind(&item)
                } else {
                    let n = self.pieces[k].variants.len();
                    let at = self.pieces[k].variants.iter().position(|v| *v == item.variant).unwrap_or(0);
                    ((0..n).map(|v| Choice::Piece(k, v)).collect(), at)
                };
                if list.len() < 2 {
                    say(g, "There is nothing else to choose");
                    return Ok(());
                }
                let next = (pos + 1) % list.len();
                let on = core::mem::replace(&mut self.preview_on, true);
                let r = self.choose(g, menu, list, next);
                self.preview_on = on;
                r?;
            }
            (4, Some(k)) => {
                let kind = self.pieces[k].kind_hash;
                menu.close();
                self.ask_kind_name(g, kind)?;
            }
            (_, Some(k)) => {
                let kind = self.pieces[k].kind_hash;
                self.labels.entry(kind).or_default().1 = true;
                self.write_labels(g)?;
                // Indices in the open pages are out of date after this.
                menu.close();
                self.refresh(g, true);
                say(g, "Moved to the clothes");
            }
        }
        Ok(())
    }

    // --- Dressing ----------------------------------------------------------------------------

    /// Who the player is now and what they wear, counting changes on their way and leaving out a
    /// preview.
    fn current(&self, g: &Game<'_>) -> Result<(ScriptHandle, Vec<Item>)> {
        let me = self.subject(g)?;
        let who = me.entity().handle()?;
        if let Some(p) = self.preview.as_ref().filter(|p| p.who == who) {
            return Ok((who, p.base.clone()));
        }
        if let Some(j) = self.busy.as_ref().filter(|j| j.who == who) {
            return Ok((who, j.items.clone()));
        }
        if let Some((j, _)) = self.last.as_ref().filter(|(j, until)| j.who == who && g.now_ms() < *until) {
            return Ok((who, j.items.clone()));
        }
        let o = Outfit::of(g, &me)?;
        let items = o.items(g);
        o.release(g);
        Ok((who, items))
    }

    /// Takes out naked body parts unless the player is surely a grown person: never on children or
    /// on models the mod can't judge.
    fn decent(&self, g: &Game<'_>, who: ScriptHandle, items: &mut Vec<Item>) {
        let model = g.ped_from_handle(who).and_then(|p| p.model().ok());
        self.decent_for(model.unwrap_or(Model::from_hash(0)), items);
    }

    fn decent_for(&self, model: Model, items: &mut Vec<Item>) {
        let naked = |i: &Item| {
            self.by_hash.get(&i.hash).is_some_and(|&k| NAKED.contains(&self.pieces[k].kind_hash))
        };
        if items.iter().any(naked) && !catalog::is_adult(sets::archetype_of(model)) {
            items.retain(|i| !naked(i));
        }
    }

    /// Sends a change of clothes. One that is still loading is dropped: the newest wins.
    fn dress(&mut self, g: &Game<'_>, mut job: Job) -> Result<()> {
        self.decent(g, job.who, &mut job.items);
        self.job += 1;
        self.busy = None;
        let id = self.job;
        let wait = self.hold_sets(&job.items);
        let hashes: Vec<u32> =
            job.items.iter().filter(|i| self.source_of(i.hash).is_some()).map(|i| i.hash).collect();
        if wait.is_empty() && (hashes.is_empty() || catalog::lists(&hashes)) {
            return self.put_on(g, job);
        }
        viper::log!("appearance: waiting for {} sets for {}", wait.len(), job.what);
        self.busy = Some(job.clone());
        let this = self.this.clone();
        let all_in = move |_: &Game<'_>| wait.iter().all(|w| sets::ready(*w)) && catalog::lists(&hashes);
        g.when(SET_LOAD_MS, all_in, move |g, loaded| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.job != id {
                return Ok(());
            }
            w.busy = None;
            if !loaded {
                viper::log!("appearance: not every set loaded in time");
            }
            if let Err(e) = w.put_on(g, job) {
                say(g, &format!("Can't do this: {e}"));
            }
            Ok(())
        });
        Ok(())
    }

    fn source_of(&self, hash: u32) -> Option<usize> {
        self.by_hash.get(&hash).and_then(|&k| self.pieces[k].source)
    }

    /// Asks for the sets these pieces come from. Returns the requests to wait for.
    fn hold_sets(&mut self, items: &[Item]) -> Vec<u16> {
        let sources: BTreeSet<usize> = items.iter().filter_map(|i| self.source_of(i.hash)).collect();
        let mut wait = Vec::new();
        for s in sources {
            self.uses += 1;
            self.used.insert(s, self.uses);
            if !self.holds.contains_key(&s) {
                let Some(word) = self.cache.as_ref().and_then(|c| c.sources.get(s)).and_then(|s| sets::start(*s)) else {
                    viper::log!("appearance: the game refused set {s}");
                    continue;
                };
                self.holds.insert(s, word);
            }
            // Also a request made earlier that isn't done yet.
            wait.extend(self.holds.get(&s).copied().filter(|w| !sets::ready(*w)));
        }
        wait
    }

    /// Lets go of the sets nothing needs any more.
    fn drop_sets(&mut self, worn: &[Item]) {
        let mut keep: BTreeSet<usize> = BTreeSet::new();
        let base = self.preview.iter().flat_map(|p| p.base.iter());
        let before = self.before.iter().flat_map(|b| b.1.iter());
        let next = self.near.iter();
        let soon = self.expecting.iter().flatten();
        let last = self.last.iter().flat_map(|l| l.0.items.iter());
        let now = self.busy.iter().flat_map(|j| j.items.iter());
        let others = self.others.iter().flat_map(|o| o.now.iter().chain(o.before.iter()));
        let all = self.worn_by.iter().flat_map(|w| w.1.iter());
        for i in worn.iter().chain(others).chain(all).chain(base).chain(before).chain(next).chain(soon).chain(last).chain(now) {
            keep.extend(self.source_of(i.hash));
        }
        // The sets used last stay: the player may come back to them.
        let mut spare: Vec<(u64, usize)> = self
            .holds
            .keys()
            .filter(|s| !keep.contains(s))
            .map(|&s| (self.used.get(&s).copied().unwrap_or(0), s))
            .collect();
        spare.sort_unstable_by(|a, b| b.cmp(a));
        keep.extend(spare.iter().take(SPARE_SETS).map(|s| s.1));
        self.holds.retain(|s, word| {
            let kept = keep.contains(s);
            if !kept {
                sets::stop(*word);
            }
            kept
        });
    }

    /// Asks early for the sets of the pieces around the previewed one.
    fn wide_hold(&mut self) {
        let Some(p) = self.preview.as_ref() else { return };
        let n = p.list.len();
        let hash = |c: Choice| match c {
            Choice::Piece(i, v) => Some(Item { hash: self.pieces[i].hash, variant: self.pieces[i].variants[v] }),
            Choice::Set(_) => None,
        };
        let near: Vec<Item> =
            (1..=10).chain((n.saturating_sub(4))..n).filter_map(|s| hash(p.list[(p.pos + s) % n])).collect();
        self.hold_sets(&near);
        self.near = near;
    }

    /// Dresses the player; every set needed is loaded.
    fn put_on(&mut self, g: &Game<'_>, job: Job) -> Result<()> {
        if g.ped_from_handle(job.who).is_none() {
            return Err(Error::EntityGone);
        }
        let asked = g.now_ms();
        let ready = match self.prepared.iter().position(|r| r.want == job.items) {
            Some(i) => self.prepared.remove(i),
            None => fast::prepare(g, &job.items)?,
        };
        let skipped = ready.want.len() - ready.items.len();
        if skipped > 0 {
            viper::log!("appearance: {skipped} of {} pieces refused", ready.want.len());
        }
        if fast::is_loaded(ready.outfit) {
            return self.show(g, job, ready, asked);
        }
        self.busy = Some(Job { who: job.who, items: ready.items.clone(), what: job.what.clone() });
        let id = self.job;
        let this = self.this.clone();
        let o = ready.outfit;
        g.when(STREAM_MS, move |_| fast::is_loaded(o), move |g, loaded| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.job != id {
                // Something newer was chosen meanwhile.
                o.release(g);
                return Ok(());
            }
            w.busy = None;
            let r = if !loaded {
                o.release(g);
                Err(Error::Refused("the clothes didn't load in time"))
            } else {
                w.show(g, job, ready, asked)
            };
            if let Err(e) = r {
                say(g, &format!("Can't do this: {e}"));
            }
            Ok(())
        });
        Ok(())
    }

    /// Puts a loaded outfit on. If it doesn't show within [`SHOW_MS`] and nothing newer was chosen,
    /// puts it on once more: the game can miss a change that comes during another.
    fn show(&mut self, g: &Game<'_>, job: Job, ready: fast::Ready, asked: u64) -> Result<()> {
        let skipped = ready.want.len() - ready.items.len();
        if !fast::apply(ready.outfit, job.who) {
            ready.outfit.release(g);
            return Err(Error::EntityGone);
        }
        let what = job.what.clone();
        viper::log!("appearance: {what} sent after {} ms", g.now_ms() - asked);
        let _ = skipped;
        self.worn_by.retain(|w| w.0 != job.who && g.ped_from_handle(w.0).is_some());
        self.worn_by.push((job.who, ready.items.clone()));
        let sent = Job { who: job.who, items: ready.items.clone(), what: job.what };
        let early = self.last.as_ref().is_some_and(|(_, until)| g.now_ms() + SETTLE_MS < until + SHOW_MS);
        self.busy = None;
        let id = self.job;
        self.last = Some((sent, g.now_ms() + SETTLE_MS));
        let (this, items, who) = (self.this.clone(), ready.items, job.who);
        let check = items.clone();
        let check_log = items.clone();
        let shown = move |g: &Game<'_>| g.ped_from_handle(who).is_some_and(|p| fast::wears(g, &p, &check));
        let outfit = ready.outfit;
        g.when(SHOW_MS, shown, move |g, ok| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(w) = this.try_borrow() else { return Ok(()) };
            if w.job != id {
                return Ok(());
            }
            if skipped == 0 {
                say(g, &what);
            } else {
                say(g, &format!("{what} ({skipped} pieces don't fit)"));
            }
            if !ok {
                viper::log!("appearance: {what}: not shown yet");
                if let Some(p) = g.ped_from_handle(who) {
                    fast::log_difference(g, &p, &check_log);
                }
                if early {
                    fast::apply(outfit, who);
                }
            }
            Ok(())
        });
        if self.preview.is_some() {
            self.expect_next(g);
        }
        // The game still uses the outfit while the ped changes.
        let this = self.this.clone();
        g.after(FREE_MS, move |g| {
            outfit.release(g);
            let Some(this) = this.upgrade() else { return Ok(()) };
            if let Ok(mut w) = this.try_borrow_mut() {
                w.drop_sets(&items);
            }
            Ok(())
        });
        Ok(())
    }

    /// Streams in what the player may choose next, so that it shows at once.
    fn expect_next(&mut self, g: &Game<'_>) {
        let Some(p) = self.preview.as_ref() else { return };
        let (id, n) = (p.id, p.list.len());
        let mut next: Vec<Choice> = Vec::new();
        for step in [1, n - 1, 2, 3, n.saturating_sub(2)] {
            let c = p.list[(p.pos + step) % n];
            if c != p.list[p.pos] && !next.contains(&c) {
                next.push(c);
            }
        }
        if let Choice::Piece(i, v) = p.list[p.pos] {
            let styles = self.pieces[i].variants.len();
            if styles > 1 {
                next.push(Choice::Piece(i, (v + 1) % styles));
            }
        }
        let wants: Vec<Vec<Item>> = next
            .into_iter()
            .map(|c| {
                let mut w = self.with(&p.base, c);
                self.decent(g, p.who, &mut w);
                w
            })
            .collect();
        // What is no longer near.
        let old = core::mem::take(&mut self.prepared);
        for r in old {
            if wants.contains(&r.want) {
                self.prepared.push(r);
            } else {
                r.outfit.release(g);
            }
        }
        self.expecting = wants.clone();
        for want in wants {
            if self.prepared.iter().any(|r| r.want == want) {
                continue;
            }
            self.hold_sets(&want);
            let sources: BTreeSet<usize> = want.iter().filter_map(|i| self.source_of(i.hash)).collect();
            let words: Vec<u16> = sources.iter().filter_map(|s| self.holds.get(s).copied()).collect();
            let hashes: Vec<u32> =
                want.iter().filter(|i| self.source_of(i.hash).is_some()).map(|i| i.hash).collect();
            let this = self.this.clone();
            let all_in = move |_: &Game<'_>| words.iter().all(|w| sets::ready(*w)) && catalog::lists(&hashes);
            g.when(SET_LOAD_MS, all_in, move |g, loaded| {
                let Some(this) = this.upgrade() else { return Ok(()) };
                let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
                let wanted = w.preview.as_ref().is_some_and(|p| p.id == id);
                if loaded && wanted && !w.prepared.iter().any(|r| r.want == want) {
                    match fast::prepare(g, &want) {
                        Ok(r) => w.prepared.push(r),
                        Err(e) => viper::log!("appearance: not prepared: {e}"),
                    }
                }
                Ok(())
            });
        }
    }

    /// Lets go of what was prepared for a preview.
    fn forget_next(&mut self, g: &Game<'_>) {
        self.expecting.clear();
        self.near.clear();
        for r in core::mem::take(&mut self.prepared) {
            r.outfit.release(g);
        }
    }

    /// Dresses the player for good (ends a preview). Says so if it can't.
    fn change(&mut self, g: &Game<'_>, who: ScriptHandle, old: &[Item], items: Vec<Item>, what: String) -> bool {
        self.remember(who, old);
        self.forget_next(g);
        self.preview = None;
        match self.dress(g, Job { who, items, what }) {
            Ok(()) => true,
            Err(e) => {
                say(g, &format!("Can't do this: {e}"));
                false
            }
        }
    }

    fn remember(&mut self, who: ScriptHandle, items: &[Item]) {
        if !self.before.iter().any(|b| b.0 == who) {
            self.before.push((who, items.to_vec()));
        }
    }

    /// Whether putting `new` on takes `old` off.
    fn replaces(new: &Piece, old: &Piece) -> bool {
        use Slot::*;
        if new.body || old.body {
            return new.body && old.body && new.kind_hash == old.kind_hash;
        }
        match new.slot {
            Body => false,
            Piercing | Other | Nails => new.ty == old.ty,
            Full => matches!(old.slot, Full | Top | Jacket | Bottom | BaseTop | BaseBottom),
            Top | Bottom => old.slot == new.slot || old.slot == Full,
            s => old.slot == s,
        }
    }

    fn slot_of(&self, hash: u32) -> Slot {
        self.by_hash.get(&hash).map_or(Slot::Body, |&k| self.pieces[k].slot)
    }

    /// `base` with clothes taken off and `extra` put on.
    fn redress(&self, base: &[Item], extra: &[Item]) -> Vec<Item> {
        // A hair or make-up set leaves the clothes on.
        let clothes = extra.iter().any(|i| !is_body(self.slot_of(i.hash)));
        let mut out: Vec<Item> = base
            .iter()
            .copied()
            .filter(|i| !(clothes && !is_body(self.slot_of(i.hash))) && !extra.iter().any(|e| e.hash == i.hash))
            .collect();
        out.extend_from_slice(extra);
        out
    }

    fn label(&self, c: Choice) -> &str {
        match c {
            Choice::Piece(i, _) => &self.pieces[i].label,
            Choice::Set(i) => &self.sets[i].label,
        }
    }

    /// `base` wearing the choice.
    fn with(&self, base: &[Item], c: Choice) -> Vec<Item> {
        match c {
            Choice::Piece(i, v) => {
                let p = &self.pieces[i];
                let mut out: Vec<Item> = base
                    .iter()
                    .copied()
                    .filter(|it| {
                        it.hash != p.hash
                            && !((self.replace || p.body)
                                && self.by_hash.get(&it.hash).is_some_and(|&k| Self::replaces(p, &self.pieces[k])))
                    })
                    .collect();
                out.push(Item { hash: p.hash, variant: p.variants[v] });
                out
            }
            Choice::Set(i) => {
                let items: Vec<Item> = self.sets[i].items.iter().map(|&(hash, variant)| Item { hash, variant }).collect();
                self.redress(base, &items)
            }
        }
    }

    /// Wears `list[pos]`, or opens a preview of it.
    fn choose(&mut self, g: &Game<'_>, menu: &mut Menu, list: Vec<Choice>, pos: usize) -> Result<()> {
        let (who, base) = self.current(g)?;
        let c = list[pos];
        if !self.preview_on {
            let (items, what) = (self.with(&base, c), format!("Wearing: {}", self.label(c)));
            self.change(g, who, &base, items, what);
            return Ok(());
        }
        if self.shop_on && !self.screen.failed() {
            return self.open_shop(g, menu, list, Some(pos), "", Vec::new());
        }
        self.remember(who, &base);
        self.preview = Some(Preview { who, base, list, pos, id: 0 });
        if self.show_preview(g) {
            menu.push(page(PREVIEW, "", Vec::new()));
            self.preview_page(g, menu);
        }
        Ok(())
    }

    /// Puts the previewed choice on and starts its time.
    fn show_preview(&mut self, g: &Game<'_>) -> bool {
        self.next_id += 1;
        let id = self.next_id;
        let Some(p) = self.preview.as_mut() else { return false };
        p.id = id;
        let (who, base, c) = (p.who, p.base.clone(), p.list[p.pos]);
        let job = Job { who, items: self.with(&base, c), what: format!("Preview: {}", self.label(c)) };
        if let Err(e) = self.dress(g, job) {
            self.preview = None;
            say(g, &format!("Can't do this: {e}"));
            return false;
        }
        self.custom_shape(g);
        self.wide_hold();
        if self.shop.is_some() {
            // No hurry on the wardrobe screen.
            return true;
        }
        let this = self.this.clone();
        g.after(self.preview_ms, move |g| {
            let Some(this) = this.upgrade() else { return Ok(()) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(()) };
            if w.preview.as_ref().is_some_and(|p| p.id == id) {
                w.end_preview(g, "Preview ended");
            }
            Ok(())
        });
        true
    }

    // --- Custom models -----------------------------------------------------------------------

    /// The folders and models in `path` (under the custom models' folder).
    fn custom_page(&mut self, g: &Game<'_>, path: &str, level: usize) -> Page {
        let full = if path.is_empty() { custom::ROOT.to_string() } else { format!("{}/{path}", custom::ROOT) };
        let (folders, models) = custom::list(g, &full);
        let (mut rows, mut to) = (Vec::new(), Vec::new());
        if !models.is_empty() {
            rows.push(Row::submenu("Models").detail(format!("{}", models.len())).description("Your models in this section, on the wardrobe screen."));
            to.push(None);
        }
        for f in folders.into_iter().filter(|f| custom::filled(g, &format!("{full}/{f}"))) {
            let next = if path.is_empty() { f.clone() } else { format!("{path}/{f}") };
            let place = next.split_once('/').map_or(String::new(), |x| x.1.replace('/', SEP));
            rows.push(Row::submenu(f).description(about::section(&place)));
            to.push(Some(next));
        }
        if rows.is_empty() {
            rows.push(Row::action("No models here").description(format!("Put yours in mods/viper_appearance_menu/{full}. The file _read_me.txt there says how.")));
            to.clear();
        }
        self.custom.truncate(level);
        self.custom.push((path.to_string(), to));
        let name = path.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("Custom models");
        page(CUSTOM + level as u32, name, rows)
    }

    fn custom_event(&mut self, g: &Game<'_>, menu: &mut Menu, level: usize, row: usize) -> Result<()> {
        let Some((path, rows)) = self.custom.get(level) else { return Ok(()) };
        let path = path.clone();
        match rows.get(row).cloned() {
            Some(Some(next)) => {
                let p = self.custom_page(g, &next, level + 1);
                menu.push(p);
            }
            Some(None) => {
                let (_, models) = custom::list(g, &format!("{}/{path}", custom::ROOT));
                let (mut list, mut names) = (Vec::new(), Vec::new());
                let mut files = Vec::new();
                for m in models {
                    let base = if m.base != 0 { m.base } else { self.custom_base(g, &path, m.picture.is_some()).unwrap_or(0) };
                    let Some(&i) = self.by_hash.get(&base) else {
                        viper::log!("custom: {}: no piece {base:08X}", m.name);
                        continue;
                    };
                    if m.base == 0 {
                        // Written down, so that the player can choose another.
                        let text = format!("name = {}\r\nbase = {base:08X}\r\n", m.name);
                        let _ = g.write_mod_file(&format!("{}/{path}/{}/{}", custom::ROOT, m.folder, custom::MODEL), text.as_bytes());
                    }
                    files.push(m.changes().then(|| m.clone()));
                    let v = m.style.and_then(|s| self.pieces[i].variants.iter().position(|x| *x == s)).unwrap_or(0);
                    list.push(Choice::Piece(i, v));
                    names.push(m.name);
                }
                if list.is_empty() {
                    say(g, "No model here has a base the game knows");
                    return Ok(());
                }
                let place = path.split_once('/').map_or(String::new(), |x| x.1.replace('/', SEP));
                self.custom_files = files;
                if self.shop_on && !self.screen.failed() {
                    self.open_shop(g, menu, list, Some(0), &place, names)?;
                } else {
                    self.choose(g, menu, list, 0)?;
                }
            }
            None => {}
        }
        Ok(())
    }

    /// A piece of the section to stand a model on: one made for this body.
    fn custom_base(&self, g: &Game<'_>, path: &str, picture: bool) -> Option<u32> {
        let female = self.subject(g).ok().and_then(|p| p.model().ok()).and_then(|m| catalog::is_female(sets::archetype_of(m)));
        let mark = if female == Some(true) { "_FR1_" } else { "_MR1_" };
        let place = path.split_once('/').map_or("", |x| x.1);
        let here = |p: &&Piece| {
            let steps: Vec<String> = p.kind.split(SEP).map(custom::folder_name).collect();
            let at = steps.join("/");
            at == place || at.strip_prefix(place).is_some_and(|r| r.starts_with('/'))
        };
        let mut all = self.pieces.iter().filter(here);
        let first = all.clone().next()?.hash;
        if picture {
            // One that shows it, if there is one.
            let shows = |p: &&Piece| catalog::model_of(p.hash, p.variants[0]).is_some_and(mesh::has_picture);
            if let Some(p) = all.clone().take(400).find(shows) {
                return Some(p.hash);
            }
        }
        Some(all.find(|p| p.raw.contains(mark)).map_or(first, |p| p.hash))
    }

    /// Puts the shape of the chosen custom model on its piece, or takes an earlier one off.
    fn custom_shape(&mut self, g: &Game<'_>) {
        let Some(p) = self.preview.as_ref() else { return };
        let (pos, who, c) = (p.pos, p.who, p.list[p.pos]);
        let Choice::Piece(i, v) = c else { return };
        let (hash, variant) = (self.pieces[i].hash, self.pieces[i].variants[v]);
        match self.custom_files.get(pos) {
            Some(Some(m)) => {
                let model = mesh::Model {
                    label: &m.name,
                    file: m.file.as_deref(),
                    picture: m.picture.as_deref(),
                    normal: m.normal.as_deref(),
                    shine: m.shine.as_deref(),
                    palette: m.palette.as_deref(),
                    hide: &m.hide,
                    numbers: &m.numbers,
                    keep_maps: m.keep_maps,
                    copy: None,
                };
                if let Err(e) = mesh::wear(g, &self.mesh, &model, hash, variant, who) {
                    let _ = g.notify(&mesh::why(&m.name, e));
                    viper::log!("custom: {}: {e}", m.name);
                }
            }
            _ => mesh::take_off(&self.mesh, hash),
        }
    }

    /// Takes off all clothes and puts on the custom models marked for tests, each on a copy of its
    /// base's model; a new character next to the player wears the bases themselves.
    fn test_pieces(&mut self, g: &Game<'_>) -> Result<()> {
        let mut found = Vec::new();
        custom::tests(g, custom::ROOT, &mut found);
        if found.is_empty() {
            say(g, "No custom model has test = yes in its model.txt");
            return Ok(());
        }
        self.leave_previews(g);
        self.test_trace(g);
        let (who, base) = self.current(g)?;
        // The body stays; pieces the lists don't know stay too.
        let mut items: Vec<Item> =
            base.iter().copied().filter(|it| self.by_hash.get(&it.hash).map_or(true, |&k| self.pieces[k].body)).collect();
        let mut wear = Vec::new();
        // The player wears pieces of their own (copies of the bases' models); others the bases.
        let mut others = items.clone();
        for m in found {
            let Some(&i) = self.by_hash.get(&m.base) else {
                viper::log!("custom: {}: no piece {:08X}", m.name, m.base);
                continue;
            };
            let p = &self.pieces[i];
            let Some(&first) = p.variants.first() else { continue };
            let variant = m.style.filter(|s| p.variants.contains(s)).unwrap_or(first);
            items.retain(|it| it.hash != p.hash);
            others.retain(|it| it.hash != p.hash);
            others.push(Item { hash: p.hash, variant });
            let (mut hash, label) = (p.hash, p.label.clone());
            let mut made = None;
            if let Some(id) = catalog::model_of(hash, variant) {
                let have = self.copies.iter().find(|c| c.original == id).copied();
                match have.map_or_else(|| copy::make(id), Ok) {
                    Ok(c) => {
                        if have.is_none() {
                            self.copies.push(c);
                        }
                        let own = copy::piece_hash(&m.name);
                        match copy::add_piece(hash, variant, own, c.id) {
                            Ok(()) => {
                                guard::know(own, hash);
                                guard::made(own);
                                let _ = g.write_mod_file(guard::FILE, guard::text().as_bytes());
                                hash = own;
                                made = Some(c);
                            }
                            Err(e) => viper::log!("copy: {label}: {e}"),
                        }
                    }
                    Err(e) => viper::log!("copy: {label}: {e}"),
                }
            }
            items.push(Item { hash, variant });
            wear.push((hash, variant, m, made));
        }
        let names: Vec<&str> = wear.iter().map(|w| w.2.name.as_str()).collect();
        let what = format!("Test pieces: {}", names.join(", "));
        for (hash, variant, m, made) in &wear {
            let model = mesh::Model {
                label: &m.name,
                file: m.file.as_deref(),
                picture: m.picture.as_deref(),
                normal: m.normal.as_deref(),
                shine: m.shine.as_deref(),
                palette: m.palette.as_deref(),
                hide: &m.hide,
                numbers: &m.numbers,
                keep_maps: m.keep_maps,
                copy: *made,
            };
            if let Err(e) = mesh::wear(g, &self.mesh, &model, *hash, *variant, who) {
                let _ = g.notify(&mesh::why(&m.name, e));
                viper::log!("custom: {}: {e}", m.name);
            }
        }
        // The copies are loaded first and changed before anyone wears them (the graphics card keeps
        // what it saw first); then the player is dressed, and a new character in the bases stands
        // next to them.
        let copies: Vec<copy::Copy> = wear.iter().filter_map(|w| w.3).collect();
        let pieces: Vec<u32> = wear.iter().filter(|w| w.3.is_some()).map(|w| w.0).collect();
        let early = fast::prepare(g, &items).ok().map(|r| r.outfit);
        let started = g.now_ms();
        let this = self.this.clone();
        let shapes = self.mesh.clone();
        g.every(1, move |g| {
            let ready = copies.iter().all(|c| c.object() != 0) && mesh::shaped(&shapes, &pieces);
            if !ready && g.now_ms() < started + TEST_COPY_MS {
                return Ok(Flow::Continue);
            }
            for c in &copies {
                viper::log!("copy: {:016X} {}", c.id, if c.object() != 0 { "loaded" } else { "not loaded" });
            }
            if let Some(this) = this.upgrade() {
                if let Ok(mut w) = this.try_borrow_mut() {
                    w.change(g, who, &base, items.clone(), what.clone());
                    w.test_twin(g, others.clone());
                }
            }
            if let Some(o) = early {
                g.after(TEST_COPY_MS, move |g| {
                    o.release(g);
                    Ok(())
                });
            }
            Ok(Flow::Stop)
        });
        Ok(())
    }

    /// Test: watch the ranges in trace.txt ("address length" in hex; "- rva" leaves an instruction
    /// out) for 20 seconds and log who reads them.
    fn test_trace(&self, g: &Game<'_>) {
        let text = g.read_mod_text("trace.txt").unwrap_or_default();
        let ranges: Vec<(usize, usize)> = text
            .lines()
            .filter_map(|l| {
                let mut w = l.split_whitespace().map(|x| usize::from_str_radix(x.trim_start_matches("0x"), 16).ok());
                Some((w.next()??, w.next()??))
            })
            .collect();
        if ranges.is_empty() {
            return;
        }
        let skip: Vec<usize> = text
            .lines()
            .filter_map(|l| l.trim().strip_prefix('-').and_then(|x| usize::from_str_radix(x.trim().trim_start_matches("0x"), 16).ok()))
            .collect();
        trace::ignore(&skip);
        viper::log!("trace: {}", trace::watch(&ranges));
        let until = g.now_ms() + 20_000;
        let mut from = trace::drain(usize::MAX).1;
        let mut said = alloc::collections::BTreeSet::new();
        g.every(1, move |g| {
            let (seen, next, calls) = trace::drain(from);
            from = next;
            for (rip, offset) in seen {
                if said.insert((rip, offset & 0xFFFF_FFFF)) {
                    let st = trace::stack((offset >> 32) as usize);
                    viper::log!("trace: range {} +{:X} at {rip:X} ({calls}) from {:X?}", (offset >> 12) & 0xF, offset & 0xFFF, st);
                    viper::log!("trace:   rbx rsi rdi r12 r13 r14 r15 rcx {:X?}", trace::regs((offset >> 32) as usize));
                }
            }
            if g.now_ms() > until {
                trace::stop();
                viper::log!("trace: stopped");
                return Ok(Flow::Stop);
            }
            Ok(Flow::Continue)
        });
    }

    /// A character of the player's model next to the player, in `items`.
    fn test_twin(&mut self, g: &Game<'_>, items: Vec<Item>) {
        if let Some(old) = self.test_clone.take().and_then(|h| g.ped_from_handle(h)) {
            let _ = old.entity().delete();
        }
        let Ok(me) = g.player() else { return };
        let (Ok(model), Ok(at), Ok(heading), Ok(basis)) = (me.model(), me.position(), me.heading(), me.basis()) else { return };
        let twin = match g.spawn_ped(model, at + basis[0] * 1.2, heading) {
            Ok(p) => p,
            Err(e) => {
                say(g, &format!("Can't make the second character: {e}"));
                return;
            }
        };
        let _ = twin.stand_still(None);
        let Ok(who) = twin.entity().handle() else { return };
        self.test_clone = Some(who);
        let ready = match fast::prepare(g, &items) {
            Ok(r) => r,
            Err(e) => {
                say(g, &format!("Can't dress the second character: {e}"));
                return;
            }
        };
        let o = ready.outfit;
        g.when(TEST_COPY_MS, move |_| fast::is_loaded(o), move |g, loaded| {
            if loaded && g.ped_from_handle(who).is_some() {
                let ok = fast::apply(o, who);
                viper::log!("copy: the second character wears the bases: {ok}");
            } else {
                say(g, "The second character's clothes didn't load in time");
            }
            g.after(3_000, move |g| {
                o.release(g);
                Ok(())
            });
            Ok(())
        });
    }

    /// Makes the folders for custom models, with the sections of the lists.
    fn make_custom_tree(&self, g: &Game<'_>) {
        let mut sections: BTreeMap<String, Vec<(u32, String)>> = BTreeMap::new();
        for p in &self.pieces {
            let top = p.kind.split(SEP).next().unwrap_or("");
            if LAST.contains(&top) || top == "Custom" {
                continue;
            }
            let steps: Vec<String> = p.kind.split(SEP).map(custom::folder_name).collect();
            let path = format!("{}/{}", if p.body { "Body" } else { "Clothes" }, steps.join("/"));
            let list = sections.entry(path).or_default();
            if list.len() < 20 {
                list.push((p.hash, p.label.clone()));
            }
        }
        custom::make_tree(g, sections.into_iter().map(|(path, pieces)| custom::Section { path, pieces }).collect());
    }

    // --- The wardrobe screen -----------------------------------------------------------------

    /// Opens the wardrobe screen on these choices; `pos` is the one to begin with (`None`: the one
    /// that is worn). `place` is the section they come from.
    fn open_shop(&mut self, g: &Game<'_>, menu: &mut Menu, mut list: Vec<Choice>, pos: Option<usize>, place: &str, names: Vec<String>) -> Result<()> {
        let (who, base) = self.current(g)?;
        if names.is_empty() {
            self.custom_files.clear();
        }
        self.remember(who, &base);
        // Several styles of one piece: that piece, in its style.
        let mut pos = pos;
        if let Some(&Choice::Piece(i, _)) = list.first() {
            if names.is_empty() && list.len() > 1 && list.iter().all(|c| matches!(c, Choice::Piece(j, _) if *j == i)) {
                list = alloc::vec![list[pos.unwrap_or(0)]];
                pos = Some(0);
            }
        }
        // Worn pieces in the style they are worn in.
        for c in list.iter_mut() {
            if let Choice::Piece(i, v) = c {
                let p = &self.pieces[*i];
                let worn = base.iter().find(|w| w.hash == p.hash);
                if let (Some(w), 0) = (worn, *v) {
                    *v = p.variants.iter().position(|x| *x == w.variant).unwrap_or(0);
                }
            }
        }
        let worn = |c: &Choice| matches!(c, Choice::Piece(i, _) if base.iter().any(|w| w.hash == self.pieces[*i].hash));
        let pos = pos.unwrap_or_else(|| list.iter().position(worn).unwrap_or(0));
        let place = match (place, list[pos]) {
            ("", Choice::Piece(i, _)) => self.pieces[i].kind.to_string(),
            (p, _) => p.to_string(),
        };
        let (title, sub) = match place.rsplit_once(SEP) {
            Some((up, last)) => (last.to_string(), up.replace(SEP, " - ")),
            None if place.is_empty() => ("Outfits".to_string(), String::new()),
            None => (place.clone(), String::new()),
        };
        let shown: Vec<usize> = (0..list.len()).collect();
        let rows = shown.iter().map(|_| Row::action("")).collect();
        self.preview = Some(Preview { who, base, list, pos, id: 0 });
        self.shop = Some(Shop { title: title.to_uppercase(), sub, shown, search: String::new(), place, names });
        if !self.show_preview(g) {
            self.shop = None;
            return Ok(());
        }
        let mut p = Page::new(SHOP, "", rows).with_search().drawn_by_mod();
        p.select(pos);
        menu.push(p);
        self.draw_shop(g, menu);
        Ok(())
    }

    /// Brings the screen and the camera up to date.
    fn draw_shop(&mut self, g: &Game<'_>, menu: &Menu) {
        let (Some(shop), Some(p)) = (self.shop.as_ref(), self.preview.as_ref()) else { return };
        let at = menu.page().map_or(0, |p| p.selected());
        let n = shop.shown.len();
        let top = at.saturating_sub(screen::ROWS / 2).min(n.saturating_sub(screen::ROWS));
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut rows: Vec<String> = Vec::new();
        for &i in shop.shown.iter().skip(top).take(screen::ROWS) {
            let c = p.list[i];
            let (detail, worn) = match c {
                Choice::Piece(k, _) => {
                    let piece = &self.pieces[k];
                    let d = match piece.variants.len() {
                        1 => String::new(),
                        n => format!("{n} styles"),
                    };
                    (d, p.base.iter().any(|w| w.hash == piece.hash))
                }
                Choice::Set(k) => (format!("{} pieces", self.sets[k].items.len()), false),
            };
            let name = shop.names.get(i).map_or(self.label(c), |n| n.as_str());
            rows.push(format!("{}\t{detail}\t{}", clean(name), u8::from(worn)));
        }
        let (mut style, mut about) = (String::new(), String::new());
        let mut place = shop.place.clone();
        if n > 0 {
            match p.list[p.pos] {
                Choice::Piece(k, v) => {
                    let piece = &self.pieces[k];
                    if piece.variants.len() > 1 {
                        style = format!("{}\t{}/{}", clean(&self.style_name(g, piece, v)), v + 1, piece.variants.len());
                    }
                    place = piece.kind.to_string();
                    about = format!("{}\n{}", self.code(piece.hash, &piece.raw), about::section(piece.kind));
                }
                Choice::Set(k) => about = self.code(self.sets[k].hash, &self.sets[k].raw),
            }
        }
        let view = screen::View {
            title: shop.title.clone(),
            sub: shop.sub.clone(),
            search: shop.search.clone(),
            counter: format!("{}/{n}", if n == 0 { 0 } else { at + 1 }),
            rows: rows.join("\n"),
            highlighted: if n == 0 { -1 } else { (at - top) as i32 },
            style,
            about,
            hints: "Enter  wear    Backspace  back    Ins / Del  turn    Home / End  zoom".into(),
        };
        self.screen.show(g, view);
        self.camera.look(g, camera::focus(&place));
    }

    fn shop_event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) {
        if self.shop.is_none() || self.preview.is_none() {
            // Something else changed the clothes meanwhile (a preset's key).
            self.leave_shop(g);
            if menu.page().is_some_and(|p| p.id == SHOP) {
                menu.input(Input::Back);
            }
            return;
        }
        match event {
            Event::Moved { row, .. } => {
                let next = self.shop.as_ref().and_then(|s| s.shown.get(row).copied());
                let Some(p) = self.preview.as_mut() else { return };
                if let Some(i) = next.filter(|&i| i != p.pos) {
                    p.pos = i;
                    self.show_preview(g);
                }
            }
            Event::Side { right, .. } => {
                let Some(p) = self.preview.as_mut() else { return };
                if let Choice::Piece(i, v) = p.list[p.pos] {
                    let n = self.pieces[i].variants.len();
                    if n > 1 {
                        p.list[p.pos] = Choice::Piece(i, if right { (v + 1) % n } else { (v + n - 1) % n });
                        self.show_preview(g);
                    }
                }
            }
            Event::Search { text, .. } => {
                let Some(p) = self.preview.as_ref() else { return };
                let found: Vec<usize> = (0..p.list.len())
                    .filter(|&i| match p.list[i] {
                        Choice::Piece(k, _) => matches(&self.pieces[k].haystack, &text),
                        Choice::Set(k) => matches(&self.sets[k].haystack, &text),
                    })
                    .collect();
                // Stays on the same piece if it is still there.
                let at = found.iter().position(|&i| i == p.pos).unwrap_or(0);
                if let Some(page) = menu.page_mut() {
                    page.set_rows(found.iter().map(|_| Row::action("")).collect());
                    page.select(at);
                }
                let next = found.get(at).copied();
                if let Some(s) = self.shop.as_mut() {
                    (s.shown, s.search) = (found, text);
                }
                let Some(p) = self.preview.as_mut() else { return };
                if let Some(i) = next.filter(|&i| i != p.pos) {
                    p.pos = i;
                    self.show_preview(g);
                }
            }
            Event::Selected { .. } => {
                let Some(p) = self.preview.as_ref() else { return };
                if self.shop.as_ref().is_some_and(|s| s.shown.is_empty()) {
                    return;
                }
                let c = p.list[p.pos];
                let (who, mut items) = (p.who, self.with(&p.base, c));
                self.decent(g, who, &mut items);
                if let Choice::Piece(k, v) = c {
                    // The body editor goes on with the piece that is worn now.
                    let new = &self.pieces[k];
                    let (by_hash, pieces) = (&self.by_hash, &self.pieces);
                    let same = |i: &Item| by_hash.get(&i.hash).is_some_and(|&j| pieces[j].kind_hash == new.kind_hash);
                    if let Some(i) = self.body_items.get_mut(self.body_open).filter(|i| new.body && same(i)) {
                        *i = Item { hash: new.hash, variant: new.variants[v] };
                    }
                }
                let msg = format!("Wearing: {}", self.label(c));
                say(g, &msg);
                if let Some(p) = self.preview.as_mut() {
                    p.base = items;
                }
            }
            _ => {}
        }
        self.draw_shop(g, menu);
    }

    /// The camera while the menu is open and no piece is being chosen: the whole character.
    fn rest_camera(&self, g: &Game<'_>) {
        if self.camera_on {
            self.camera.look(g, camera::WHOLE);
        } else {
            self.camera.off(g);
        }
    }

    /// Leaves the wardrobe screen; what wasn't kept goes away.
    fn leave_shop(&mut self, g: &Game<'_>) {
        if self.shop.take().is_none() {
            return;
        }
        self.screen.hide(g);
        self.rest_camera(g);
        self.end_preview(g, "Wardrobe closed");
    }

    /// Dresses the player as before the preview.
    fn end_preview(&mut self, g: &Game<'_>, why: &str) {
        self.forget_next(g);
        let Some(p) = self.preview.take() else { return };
        if let Err(e) = self.dress(g, Job { who: p.who, items: p.base, what: why.to_string() }) {
            say(g, &format!("{why}, but your clothes can't be put back: {e}"));
        }
    }

    fn preview_page(&self, g: &Game<'_>, menu: &mut Menu) {
        let (Some(p), Some(page)) = (self.preview.as_ref(), menu.page_mut()) else { return };
        let c = p.list[p.pos];
        let note = format!("{}. Undone after {} s unless you keep it.", self.label(c), self.preview_ms / 1000);
        page.title = "Preview".to_string();
        let mut rows = alloc::vec![
            Row::action("Keep it").description(format!("{note} Keep it: you wear it from now on.")),
            Row::action("Next").detail(format!("{}/{}", p.pos + 1, p.list.len())).description(format!("{note} Next: tries on the next one in the list.")),
            Row::action("Previous").description(format!("{note} Previous: tries on the one before.")),
            Row::action("Cancel preview").description(format!("{note} Cancel: you look as before.")),
        ];
        if let Choice::Piece(i, v) = c {
            let piece = &self.pieces[i];
            if piece.variants.len() > 1 {
                let name = self.style_name(g, piece, v);
                rows.push(Row::action("Next style").detail(name).description(format!("Another color or variant of the same piece. {}", self.code(piece.hash, &piece.raw))));
            }
            if piece.body || piece.raw.is_empty() {
                rows.push(
                    Row::action("Set custom name...")
                        .description("Ends the preview and asks for your own name for this whole section. Leave it empty to get the usual name back."),
                );
            }
        }
        page.set_rows(rows);
    }

    fn preview_event(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) {
        if self.preview.as_ref().is_none_or(|p| p.list.is_empty()) {
            say(g, "The preview has ended");
            menu.input(Input::Back);
            return;
        }
        if let Some(Choice::Piece(i, _)) = self.preview.as_ref().map(|p| p.list[p.pos]) {
            let piece = &self.pieces[i];
            if (piece.body || piece.raw.is_empty()) && row == 4 + usize::from(piece.variants.len() > 1) {
                let kind = piece.kind_hash;
                self.end_preview(g, "Preview ended");
                menu.close();
                if let Err(e) = self.ask_kind_name(g, kind) {
                    say(g, &format!("Can't do this: {e}"));
                }
                return;
            }
        }
        match row {
            0 => {
                self.forget_next(g);
                if let Some(p) = self.preview.take() {
                    if let Choice::Piece(k, v) = p.list[p.pos] {
                        // The body editor goes on with the piece that is worn now.
                        let new = &self.pieces[k];
                        let (by_hash, pieces) = (&self.by_hash, &self.pieces);
                        let same = |i: &Item| by_hash.get(&i.hash).is_some_and(|&j| pieces[j].kind_hash == new.kind_hash);
                        if let Some(i) = self.body_items.get_mut(self.body_open).filter(|i| new.body && same(i)) {
                            *i = Item { hash: new.hash, variant: new.variants[v] };
                        }
                    }
                    let msg = format!("Wearing: {}", self.label(p.list[p.pos]));
                    say(g, &msg);
                }
                menu.input(Input::Back);
            }
            3 => {
                self.end_preview(g, "Preview cancelled");
                menu.input(Input::Back);
            }
            _ => {
                let Some(p) = self.preview.as_mut() else { return };
                let n = p.list.len();
                match row {
                    1 => p.pos = (p.pos + 1) % n,
                    2 => p.pos = (p.pos + n - 1) % n,
                    _ => {
                        if let Choice::Piece(i, v) = p.list[p.pos] {
                            p.list[p.pos] = Choice::Piece(i, (v + 1) % self.pieces[i].variants.len());
                        }
                    }
                }
                if self.show_preview(g) {
                    self.preview_page(g, menu);
                } else {
                    menu.input(Input::Back);
                }
            }
        }
    }

    fn put_back(&mut self, g: &Game<'_>) -> Result<()> {
        let (who, now) = self.current(g)?;
        let Some((_, items)) = self.before.iter().find(|b| b.0 == who).cloned() else {
            say(g, "Nothing was changed yet");
            return Ok(());
        };
        self.change(g, who, &now, items, "Your clothes are back".into());
        Ok(())
    }

    /// Finds what the player typed: `ID`, `ID STYLE` or the game's internal name.
    fn find_id(&self, text: &str) -> Option<Choice> {
        let mut words = text.split(|c: char| c.is_whitespace() || c == ':').filter(|w| !w.is_empty());
        let id = words.next()?;
        let style = words.next();
        let hashes = [hex(id), id.parse::<u32>().ok(), Some(catalog::name_hash(id))];
        for h in hashes.into_iter().flatten() {
            if let Some(&i) = self.by_hash.get(&h) {
                let vs = &self.pieces[i].variants;
                let v = match style {
                    None => 0,
                    Some(s) => hex(s)
                        .and_then(|h| vs.iter().position(|v| *v == h))
                        .or_else(|| s.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < vs.len()))?,
                };
                return Some(Choice::Piece(i, v));
            }
            if let Some(i) = self.sets.iter().position(|s| s.hash == h) {
                return Some(Choice::Set(i));
            }
        }
        None
    }

    fn ask_id(&mut self, g: &Game<'_>) -> Result<()> {
        let this = self.this.clone();
        let other = self.other;
        g.ask_text("Type an ID", "", move |g, answer| {
            let (Some(text), Some(this)) = (answer, this.upgrade()) else { return Ok(()) };
            let mut w = this.borrow_mut();
            let Some(c) = w.find_id(&text) else {
                say(g, &format!("The game has no clothing with the ID {}", text.trim()));
                return Ok(());
            };
            let now = core::mem::replace(&mut w.other, other);
            let r = w.current(g);
            w.other = now;
            let (who, base) = r?;
            let (items, what) = (w.with(&base, c), format!("Wearing: {}", w.label(c)));
            w.change(g, who, &base, items, what);
            Ok(())
        })
    }
}

impl MenuHandler for Wardrobe {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        if let Err(why) = self.load(g) {
            say(g, &format!("Appearance Menu: {why}"));
            return Err(Error::Refused(why));
        }
        self.refresh(g, false);
        self.read_presets(g);
        let name = self.other_name(g);
        Ok(self.branch_page(MAIN, name.unwrap_or("Appearance")))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected { page, row } if branch(page).is_some() => {
                if let Some(&(go, ..)) = branch(page).and_then(|b| b.get(row)) {
                    self.go(g, menu, go, false)?;
                }
            }
            Event::Toggled { page, row, on } => {
                if let Some(&(go, ..)) = branch(page).and_then(|b| b.get(row)) {
                    self.go(g, menu, go, on)?;
                }
            }
            Event::Selected { page: at, row } if (CUSTOM..CUSTOM_END).contains(&at) => {
                self.custom_event(g, menu, (at - CUSTOM) as usize, row)?;
            }
            Event::Selected { page: at, row } if (TREE..TREE_END).contains(&at) => {
                self.tree_event(g, menu, (at - TREE) as usize, row);
            }
            Event::Selected { page: NPC_SECTIONS, row: 0 } => {
                let all = (0..self.npcs.len()).filter(|&i| self.npcs[i].2 == self.npc_group).collect();
                self.become_random(g, all)?;
            }
            Event::Selected { page: NPC_SECTIONS, row } => {
                if let Some(&n) = self.npc_sections.get(row - 1) {
                    self.npc_section = n;
                    menu.push(page(NPC_LIST, n, self.npc_rows("")).with_search());
                }
            }
            Event::Search { page: NPC_LIST, text } => {
                let rows = self.npc_rows(&text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: NPC_LIST, row: 0 } => {
                let all = self.npcs_shown.clone();
                self.become_random(g, all)?;
            }
            Event::Selected { page: NPC_LIST, row } => {
                if let Some(&i) = self.npcs_shown.get(row - 1) {
                    let model = self.npcs[i].0;
                    self.become_npc(g, model, None)?;
                }
            }
            Event::Selected { page: IDS, row: 0 } => {
                // The menu makes way for the text field.
                menu.close();
                self.ask_id(g)?;
            }
            Event::Selected { page: IDS, .. } => {
                (self.kind, self.group) = (None, Group::Ids);
                menu.push(page(LIST, "All IDs", self.list_rows(g, "")).with_search());
            }
            Event::Selected { page: at, row } if (presets::PAGES..presets::PAGES + presets::LEVELS).contains(&at) => {
                self.folder_event(g, menu, (at - presets::PAGES) as usize, row)?;
            }
            Event::Search { page: at, text } if (presets::PAGES..presets::PAGES + presets::LEVELS).contains(&at) => {
                self.folder_search(g, menu, (at - presets::PAGES) as usize, &text);
            }
            Event::Selected { page: PRESET_MOVE, row } => self.move_event(g, menu, row)?,
            Event::Selected { page: PRESET, row } => self.preset_event(g, menu, row)?,
            Event::Selected { page: SHOP, .. }
            | Event::Search { page: SHOP, .. }
            | Event::Moved { page: SHOP, .. }
            | Event::Side { page: SHOP, .. } => self.shop_event(g, menu, event),
            Event::Left { page: SHOP } => self.leave_shop(g),
            Event::Selected { page: PREVIEW, row } => self.preview_event(g, menu, row),
            Event::Search { page: LIST, text } => {
                let rows = self.list_rows(g, &text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Search { page: SETS, text } => {
                let rows = self.set_rows(g, &text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: LIST, row } => {
                if let Some(&i) = self.shown.get(row) {
                    if self.preview_on || self.pieces[i].variants.len() == 1 {
                        let list = self.shown.iter().map(|&i| Choice::Piece(i, 0)).collect();
                        self.choose(g, menu, list, row)?;
                    } else {
                        self.styles_of = i;
                        menu.push(self.styles_page(g));
                    }
                }
            }
            Event::Selected { page: STYLES, row } => {
                let n = self.pieces.get(self.styles_of).map_or(0, |p| p.variants.len());
                if row < n {
                    let list = (0..n).map(|v| Choice::Piece(self.styles_of, v)).collect();
                    self.choose(g, menu, list, row)?;
                }
            }
            Event::Selected { page: SETS, row } => {
                if row < self.sets_shown.len() {
                    let list = self.sets_shown.iter().map(|&i| Choice::Set(i)).collect();
                    self.choose(g, menu, list, row)?;
                }
            }
            Event::Selected { page: WORN, row } if row == self.worn.len() => {
                menu.push(self.branch_page(BODY_MENU, "Body editor"));
            }
            Event::Selected { page: BODY_EDITOR, row } => {
                self.body_open = row;
                if let Some(p) = self.body_piece_page() {
                    menu.push(p);
                }
            }
            Event::Selected { page: BODY_PIECE, row } => self.body_event(g, menu, row)?,
            Event::Selected { page: WORN, row } => {
                if let Some(&item) = self.worn.get(row) {
                    let what = format!("Took off: {}", self.pieces[self.by_hash[&item.hash]].label);
                    let (who, now) = self.current(g)?;
                    let items: Vec<Item> = now.iter().copied().filter(|i| i.hash != item.hash).collect();
                    if self.change(g, who, &now, items, what) {
                        self.worn.remove(row);
                        if let Some(p) = menu.page_mut() {
                            let mut rows = p.rows.clone();
                            rows.remove(row);
                            p.set_rows(rows);
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
