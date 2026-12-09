//! Collectibles Highlighter (`collectibles-highlighter` v0.2.0): scans nearby pickups,
//! collectibles, and loot objects within a configurable radius and highlights them with
//! 3D world beacon markers, minimap blips, and an in-game locator menu.
//!
//! Since 0.2.0 every pickup is classified from the game's own item data: the item definition the
//! pickup's component refers to (found by matching the component's fields against the game's item
//! registry) gives the item's type, whether it is a weapon, and its display name. Categories:
//! Weapons & Ammo (red), Collectibles (yellow), Consumables (green), Magazines & Books (blue),
//! Cash & Valuables (pink), Junk & Props (white, off by default) and Unidentified (white). Each
//! has its own toggle and colour (blips and 3D markers), saved between sessions.
//!
//! Default key (rebindable in VIper's Key Bindings tab or `mods/viper_collectibles_highlighter.toml`):
//! - **F10**: Open the Collectibles Highlighter menu
//!
//! Optional unbound quick actions (bindable in Key Bindings):
//! - `toggle_highlight`: Toggle highlighting ON/OFF
//! - `cycle_radius`: Cycle scan radius (50m / 100m / 250m / 500m)
//! - `waypoint_nearest`: Set map waypoint to the nearest detected pickup/collectible

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::scene3d::{self, Instance, SceneCamera, MAX_INSTANCES};
use viper::{Blip, BlipType, Flow, Game, Item, Key, Mod, Result, TaskId, Vec3};
use viper_rt::engine;
use viper_rt::layout::game as g_layout;
use viper_rt::link::game_addr;
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.2.0";

const PAGE_MAIN: u32 = 0;
const PAGE_ITEM: u32 = 1;
const PAGE_CATS: u32 = 2;

const ROW_TOGGLE: usize = 0;
const ROW_RADIUS: usize = 1;
const ROW_BLIPS: usize = 2;
const ROW_MARKERS_3D: usize = 3;
const ROW_FLASH: usize = 4;
const ROW_RESCAN: usize = 5;
const ROW_WAYPOINT_NEAREST: usize = 6;
const ROW_CATEGORIES: usize = 7;
const ROW_ITEMS_START: usize = 8;

const ITEM_ROW_TELEPORT: usize = 0;
const ITEM_ROW_WAYPOINT: usize = 1;
const ITEM_ROW_FOCUS: usize = 2;
const ITEM_ROW_LOG: usize = 3;

/// Configurable scan radius presets (metres).
const RADIUS_PRESETS: [f32; 4] = [50.0, 100.0, 250.0, 500.0];
const DEFAULT_RADIUS_IDX: usize = 1; // 100 m

/// Cap active minimap blips so we never exhaust GTA VI's blip pool.
const MAX_BLIPS: usize = 32;
/// Cap listed items in the in-game menu.
const MAX_LISTED_ITEMS: usize = 40;

/// High `scene3d` slots (out of `0..64`), one marker mesh per colour, to minimize collision
/// with other 3D mods: `MARKER_MESH_SLOT_BASE + colour index`.
const MARKER_MESH_SLOT_BASE: u32 = 50;

/// Bytes of a pickup component searched for the item definition hash it refers to.
const PICKUP_SCAN_BYTES: usize = 0x200;

// ---------------------------------------------------------------------------
// Categories & colours
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    Weapons = 0,
    Collectibles = 1,
    Consumables = 2,
    Reading = 3,
    Valuables = 4,
    Junk = 5,
    Unidentified = 6,
}

const CATEGORY_COUNT: usize = 7;
const CATEGORIES: [Category; CATEGORY_COUNT] = [
    Category::Weapons,
    Category::Collectibles,
    Category::Consumables,
    Category::Reading,
    Category::Valuables,
    Category::Junk,
    Category::Unidentified,
];

impl Category {
    fn idx(self) -> usize {
        self as usize
    }
    fn label(self) -> &'static str {
        match self {
            Category::Weapons => "Weapons & Ammo",
            Category::Collectibles => "Collectibles",
            Category::Consumables => "Consumables",
            Category::Reading => "Magazines & Books",
            Category::Valuables => "Cash & Valuables",
            Category::Junk => "Junk & Props",
            Category::Unidentified => "Unidentified",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Category::Weapons => "weapons",
            Category::Collectibles => "collectibles",
            Category::Consumables => "consumables",
            Category::Reading => "reading",
            Category::Valuables => "valuables",
            Category::Junk => "junk",
            Category::Unidentified => "unidentified",
        }
    }
    fn default_on(self) -> bool {
        !matches!(self, Category::Junk)
    }
    fn default_color(self) -> usize {
        match self {
            Category::Weapons => COLOR_RED,
            Category::Collectibles => COLOR_YELLOW,
            Category::Consumables => COLOR_GREEN,
            Category::Reading => COLOR_BLUE,
            Category::Valuables => COLOR_PINK,
            Category::Junk | Category::Unidentified => COLOR_WHITE,
        }
    }
}

const COLOR_RED: usize = 0;
const COLOR_YELLOW: usize = 1;
const COLOR_GREEN: usize = 2;
const COLOR_BLUE: usize = 3;
const COLOR_PINK: usize = 4;
const COLOR_WHITE: usize = 5;
const COLOR_COUNT: usize = 6;
const COLOR_NAMES: [&str; COLOR_COUNT] = ["Red", "Yellow", "Green", "Blue", "Pink", "White"];
/// 3D marker diamond colour (`hi`, `lo`, beacon) per colour index.
const COLOR_RGBA: [[[f32; 4]; 3]; COLOR_COUNT] = [
    [[1.0, 0.18, 0.15, 1.0], [0.75, 0.05, 0.04, 1.0], [1.0, 0.45, 0.40, 1.0]],
    [[1.0, 0.86, 0.12, 1.0], [1.0, 0.62, 0.04, 1.0], [1.0, 0.94, 0.45, 1.0]],
    [[0.25, 1.0, 0.30, 1.0], [0.06, 0.70, 0.12, 1.0], [0.55, 1.0, 0.55, 1.0]],
    [[0.25, 0.55, 1.0, 1.0], [0.08, 0.30, 0.85, 1.0], [0.55, 0.75, 1.0, 1.0]],
    [[1.0, 0.40, 0.85, 1.0], [0.80, 0.15, 0.62, 1.0], [1.0, 0.65, 0.92, 1.0]],
    [[0.95, 0.95, 0.95, 1.0], [0.70, 0.70, 0.72, 1.0], [1.0, 1.0, 1.0, 1.0]],
];

fn color_blip_style(color: usize) -> BlipType {
    match color {
        COLOR_RED => BlipType::RED,
        COLOR_YELLOW => BlipType::YELLOW,
        COLOR_GREEN => BlipType::GREEN,
        COLOR_BLUE => BlipType::BLUE,
        COLOR_PINK => BlipType::PINK,
        _ => BlipType::NEUTRAL,
    }
}

/// Classifies an item from what the game says about it: weapon flag, type hash and display name.
/// `consumable_kind` is the type hash the game gives consumables (learned from body armour).
fn classify_item(
    item_hash: u32,
    is_weapon: bool,
    kind: u32,
    consumable_kind: Option<u32>,
    name: &str,
) -> Category {
    if is_weapon {
        return Category::Weapons;
    }
    if item_hash == Item::CURRENCY_CASH.hash() {
        return Category::Valuables;
    }
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["ammo", "rounds", "shell", "cartridge", "magazine clip", "grenade", "molotov", "explosive"]) {
        return Category::Weapons;
    }
    if has(&["magazine", "book", "comic", "newspaper", "journal", "zine", "novel", "manual", "pamphlet", "flyer", "letter", "note"]) {
        return Category::Reading;
    }
    if has(&["cash", "money", "dollar", "wallet", "jewel", "gold", "diamond", "necklace", "watch", "ring", "bracelet", "valuable", "gem", "silver", "bond"]) {
        return Category::Valuables;
    }
    if has(&["collect", "card", "figure", "figurine", "token", "relic", "artifact", "artefact", "trophy", "souvenir", "postcard", "idol", "statue", "badge", "coin", "antique", "rare", "photo", "record", "vinyl"]) {
        return Category::Collectibles;
    }
    if consumable_kind.is_some_and(|k| k == kind)
        || has(&["beer", "soda", "drink", "coffee", "food", "burger", "water", "snack", "armor", "armour", "health", "medkit", "med kit", "bandage", "pill", "energy", "juice", "candy", "chips", "sandwich", "taco", "pizza", "donut", "liquor", "whiskey", "rum", "wine", "cola", "bottle", "can of", " bar"])
    {
        return Category::Consumables;
    }
    Category::Junk
}

/// What a pickup was classified as (cached per live pickup).
#[derive(Clone, Debug)]
struct Classified {
    category: Category,
    item_hash: u32,
    name: String,
}

/// Repeating tick interval (ms) for 3D marker animation and periodic pickup rescanning.
const TICK_INTERVAL_MS: u64 = 50;
/// Minimum interval (ms) between world pickup scans and blip synchronization.
const SCAN_INTERVAL_MS: u64 = 400;
/// Minimum interval (ms) between live menu distance refreshes.
const MENU_REFRESH_MS: u64 = 350;

/// Unique key for a live pickup object in the world: `(entity_address, pool_slot_and_gen)`.
type EntityKey = (usize, u32);

#[derive(Clone, Debug)]
struct DetectedItem {
    key: EntityKey,
    model_hash: u64,
    pos: Vec3,
    distance: f32,
    category: Category,
    /// The item definition hash (0 when unidentified).
    item_hash: u32,
    /// The item's game name (or a fallback label).
    name: String,
}

#[derive(Clone, Copy)]
struct TrackedBlip {
    blip: Blip,
    flashing: bool,
    color: usize,
}

struct State {
    enabled: bool,
    radius_idx: usize,
    show_blips: bool,
    show_markers_3d: bool,
    flash_blips: bool,
    /// Per-category on/off and colour index.
    cat_on: [bool; CATEGORY_COUNT],
    cat_color: [usize; CATEGORY_COUNT],
    /// Classification per live pickup.
    classified: BTreeMap<EntityKey, Classified>,
    /// How often each component offset held the item hash (picks the offset for ambiguous scans).
    offset_hits: BTreeMap<usize, u32>,
    /// Type hash consumables share (from body armour's definition).
    consumable_kind: Option<u32>,
    /// Address of the verified `PICKUP_COMPONENT` function (0: unavailable).
    pickup_comp_fn: usize,
    pickup_comp_checked: bool,
    logged_offsets: bool,
    /// Focused item key (gets a flashing pink/objective blip when selected).
    focused_key: Option<EntityKey>,

    /// Last scanned pickups/collectibles within the active radius, sorted nearest-first.
    detected: Vec<DetectedItem>,
    /// Active map blips placed by this mod.
    blips: BTreeMap<EntityKey, TrackedBlip>,

    /// Which colour's procedural 3D marker GLB is registered in `scene3d`.
    mesh_registered: [bool; COLOR_COUNT],
    /// Whether we currently own live `scene3d` instances that need clearing when turned off.
    markers_active: bool,

    /// Last scan timestamp (ms).
    last_scan_ms: u64,
    /// Last menu live-refresh timestamp (ms).
    last_menu_refresh_ms: u64,
    /// Repeating background task ID.
    tick_task: Option<TaskId>,

    /// Snapshot of items currently displayed in `PAGE_MAIN`.
    menu_items: Vec<DetectedItem>,
    /// Item currently open in `PAGE_ITEM`.
    open_item: Option<DetectedItem>,
}

impl State {
    fn new() -> Self {
        Self {
            enabled: true,
            radius_idx: DEFAULT_RADIUS_IDX,
            show_blips: true,
            show_markers_3d: true,
            flash_blips: false,
            cat_on: CATEGORIES.map(|c| c.default_on()),
            cat_color: CATEGORIES.map(|c| c.default_color()),
            classified: BTreeMap::new(),
            offset_hits: BTreeMap::new(),
            consumable_kind: None,
            pickup_comp_fn: 0,
            pickup_comp_checked: false,
            logged_offsets: false,
            focused_key: None,
            detected: Vec::new(),
            blips: BTreeMap::new(),
            mesh_registered: [false; COLOR_COUNT],
            markers_active: false,
            last_scan_ms: 0,
            last_menu_refresh_ms: 0,
            tick_task: None,
            menu_items: Vec::new(),
            open_item: None,
        }
    }

    fn radius(&self) -> f32 {
        RADIUS_PRESETS[self.radius_idx.min(RADIUS_PRESETS.len() - 1)]
    }

    fn load_settings(&mut self, g: &Game<'_>) {
        let store = g.store();
        if let Some(v) = store.get_bool("collectibles_highlighter.enabled") {
            self.enabled = v;
        }
        if let Some(v) = store.get_i64("collectibles_highlighter.radius_idx") {
            if v >= 0 && (v as usize) < RADIUS_PRESETS.len() {
                self.radius_idx = v as usize;
            }
        }
        if let Some(v) = store.get_bool("collectibles_highlighter.show_blips") {
            self.show_blips = v;
        }
        if let Some(v) = store.get_bool("collectibles_highlighter.show_markers_3d") {
            self.show_markers_3d = v;
        }
        if let Some(v) = store.get_bool("collectibles_highlighter.flash_blips") {
            self.flash_blips = v;
        }
        for c in CATEGORIES {
            if let Some(v) = store.get_bool(&format!("collectibles_highlighter.cat.{}.on", c.key())) {
                self.cat_on[c.idx()] = v;
            }
            if let Some(v) = store.get_i64(&format!("collectibles_highlighter.cat.{}.color", c.key())) {
                if v >= 0 && (v as usize) < COLOR_COUNT {
                    self.cat_color[c.idx()] = v as usize;
                }
            }
        }
    }

    fn save_settings(&self, g: &Game<'_>) {
        let store = g.store();
        let _ = store.set("collectibles_highlighter.enabled", self.enabled);
        let _ = store.set("collectibles_highlighter.radius_idx", self.radius_idx);
        let _ = store.set("collectibles_highlighter.show_blips", self.show_blips);
        let _ = store.set("collectibles_highlighter.show_markers_3d", self.show_markers_3d);
        let _ = store.set("collectibles_highlighter.flash_blips", self.flash_blips);
        for c in CATEGORIES {
            let _ = store.set(&format!("collectibles_highlighter.cat.{}.on", c.key()), self.cat_on[c.idx()]);
            let _ = store.set(&format!("collectibles_highlighter.cat.{}.color", c.key()), self.cat_color[c.idx()]);
        }
    }

    /// The verified `PickupComp* (u32 entityId)` function, if its bytes match this build.
    fn pickup_comp_fn(&mut self) -> usize {
        if !self.pickup_comp_checked {
            self.pickup_comp_checked = true;
            let site = g_layout::PICKUP_COMPONENT;
            let addr = game_addr(site.rva);
            let ok = sys::query(addr).is_some_and(|r| {
                r.readable() && addr + site.bytes.len() <= r.base + r.size
            }) && !site.bytes.is_empty()
                && site
                    .bytes
                    .iter()
                    .enumerate()
                    // SAFETY: the range was checked readable above.
                    .all(|(i, b)| unsafe { engine::rd::<u8>(addr + i) } == *b);
            self.pickup_comp_fn = if ok { addr } else { 0 };
            if !ok {
                viper::log!("collectibles-highlighter: pickup component lookup unavailable; pickups stay Unidentified");
            }
        }
        self.pickup_comp_fn
    }

    /// Finds the item definition a pickup refers to: the component's 4-byte fields are matched
    /// against the game's item registry (only real item hashes resolve). When several fields
    /// resolve, the offset that held the item hash most often across pickups wins.
    fn pickup_item(&mut self, obj_addr: usize) -> Option<u32> {
        let f = self.pickup_comp_fn();
        if f == 0 {
            return None;
        }
        // SAFETY: `f` is the verified PICKUP_COMPONENT; `obj_addr` is a live object from the pool.
        let comp = unsafe {
            let get: extern "C" fn(u32) -> usize = core::mem::transmute(f);
            get(engine::entity_id(obj_addr))
        };
        if comp == 0 {
            return None;
        }
        let region = sys::query(comp)?;
        if !region.readable() {
            return None;
        }
        let end = (comp + PICKUP_SCAN_BYTES).min(region.base + region.size);
        let mut hits: Vec<(usize, u32)> = Vec::new();
        let mut off = 0usize;
        while comp + off + 4 <= end {
            // SAFETY: inside the readable region checked above.
            let v = unsafe { engine::rd::<u32>(comp + off) };
            if v > 0xFFFF && v != u32::MAX && engine::item_def(v).is_some() {
                hits.push((off, v));
            }
            off += 4;
        }
        let best = hits
            .iter()
            .max_by_key(|(o, _)| self.offset_hits.get(o).copied().unwrap_or(0))
            .copied()?;
        *self.offset_hits.entry(best.0).or_insert(0) += 1;
        Some(best.1)
    }

    fn classify(&mut self, g: &Game<'_>, key: EntityKey, obj_addr: usize) -> Classified {
        if let Some(c) = self.classified.get(&key) {
            return c.clone();
        }
        if self.consumable_kind.is_none() {
            self.consumable_kind = g.item_info(Item::BODY_ARMOR).map(|i| i.kind);
        }
        let c = match self.pickup_item(obj_addr).and_then(|h| g.item_info(Item::from_hash(h))) {
            Some(info) => {
                let name = info.name.clone().unwrap_or_default();
                let category = classify_item(info.item.hash(), info.is_weapon, info.kind, self.consumable_kind, &name);
                Classified {
                    category,
                    item_hash: info.item.hash(),
                    name: if name.is_empty() { format!("Item {:08X}", info.item.hash()) } else { name },
                }
            }
            None => Classified {
                category: Category::Unidentified,
                item_hash: 0,
                name: String::new(),
            },
        };
        self.classified.insert(key, c.clone());
        if !self.logged_offsets && self.classified.len() >= 12 {
            self.logged_offsets = true;
            viper::log!(
                "collectibles-highlighter v{MOD_VERSION}: item-hash offsets in pickup components {:?}",
                self.offset_hits
            );
        }
        c
    }

    fn clear_all_blips(&mut self, g: &Game<'_>) {
        let old: Vec<TrackedBlip> = self.blips.values().copied().collect();
        self.blips.clear();
        for tb in old {
            let _ = g.remove_blip(tb.blip);
        }
    }

    fn clear_3d_markers(&mut self) {
        if self.markers_active {
            scene3d::clear();
            self.markers_active = false;
        }
    }

    fn clear_all_highlights(&mut self, g: &Game<'_>) {
        self.clear_all_blips(g);
        self.clear_3d_markers();
    }

    fn ensure_marker_mesh(&mut self, color: usize) -> bool {
        if !scene3d::is_available() || color >= COLOR_COUNT {
            return false;
        }
        if !self.mesh_registered[color] {
            let glb = build_marker_glb(color);
            let slot = MARKER_MESH_SLOT_BASE + color as u32;
            match scene3d::register_glb(slot, &glb) {
                Ok(()) => {
                    self.mesh_registered[color] = true;
                    viper::log!(
                        "collectibles-highlighter: registered {} 3D marker mesh ({} bytes) in slot {}",
                        COLOR_NAMES[color],
                        glb.len(),
                        slot
                    );
                }
                Err(e) => {
                    viper::log!("collectibles-highlighter: failed to register 3D marker mesh: {e}");
                    return false;
                }
            }
        }
        true
    }

    /// Scans nearby objects and filters to pickups/collectibles within `self.radius()`,
    /// sorted nearest-first.
    fn scan_pickups(&mut self, g: &Game<'_>) {
        self.detected.clear();
        let Ok(me) = g.player() else {
            return;
        };
        let Ok(my_pos) = me.position() else {
            return;
        };
        let radius = self.radius();

        // `g.objects_near` already returns objects within `radius` sorted nearest-first.
        let mut seen: Vec<EntityKey> = Vec::new();
        for obj in g.objects_near(my_pos, radius) {
            if !obj.is_pickup().unwrap_or(false) {
                continue;
            }
            let Ok(pos) = obj.position() else {
                continue;
            };
            let key = (obj.address(), obj.slot());
            seen.push(key);
            let class = self.classify(g, key, obj.address());
            if !self.cat_on[class.category.idx()] {
                continue;
            }
            let dist = my_pos.distance(pos);
            let model_hash = obj.model().map(|m| m.hash()).unwrap_or(0);
            let name = if class.name.is_empty() {
                short_item_label(model_hash)
            } else {
                class.name.clone()
            };
            self.detected.push(DetectedItem {
                key,
                model_hash,
                pos,
                distance: dist,
                category: class.category,
                item_hash: class.item_hash,
                name,
            });
            if self.detected.len() >= MAX_LISTED_ITEMS {
                break;
            }
        }
        // Forget classifications of pickups that are gone or out of range.
        self.classified.retain(|k, _| seen.contains(k));

        // Clear focused key if that pickup has been collected or left range.
        if let Some(fk) = self.focused_key {
            if !self.detected.iter().any(|d| d.key == fk) {
                self.focused_key = None;
            }
        }
    }

    /// Synchronizes map blips with `self.detected`.
    fn sync_blips(&mut self, g: &Game<'_>) {
        if !self.enabled || !self.show_blips {
            self.clear_all_blips(g);
            return;
        }

        // Determine the set of keys that should have blips (nearest MAX_BLIPS items).
        let target_count = self.detected.len().min(MAX_BLIPS);
        let desired = &self.detected[..target_count];

        // Remove stale blips (collected, out of radius, or vanished from the game).
        let stale_keys: Vec<EntityKey> = self
            .blips
            .iter()
            .filter(|(k, tb)| {
                !g.blip_exists(tb.blip) || !desired.iter().any(|d| d.key == **k)
            })
            .map(|(k, _)| *k)
            .collect();
        for k in stale_keys {
            if let Some(tb) = self.blips.remove(&k) {
                let _ = g.remove_blip(tb.blip);
            }
        }

        // Add blips for newly discovered pickups and update flash state.
        for item in desired {
            let want_flash = self.flash_blips || self.focused_key == Some(item.key);
            let color = self.cat_color[item.category.idx()];
            if let Some(existing) = self.blips.get_mut(&item.key) {
                if existing.color != color {
                    let _ = g.set_blip_style(existing.blip, color_blip_style(existing.color), false);
                    let _ = g.set_blip_style(existing.blip, color_blip_style(color), true);
                    existing.color = color;
                }
                if existing.flashing != want_flash {
                    let _ = g.set_blip_style(existing.blip, BlipType::FLASH, want_flash);
                    existing.flashing = want_flash;
                }
                continue;
            }

            // Respect the game's blip pool headroom.
            if let Some((used, cap)) = g.blip_count() {
                if cap > 8 && used >= cap.saturating_sub(8) {
                    break;
                }
            }

            if let Ok(blip) = g.add_blip(BlipType::OBJECTIVE, item.pos) {
                let _ = g.set_blip_style(blip, color_blip_style(color), true);
                if want_flash {
                    let _ = g.set_blip_style(blip, BlipType::FLASH, true);
                }
                let _ = g.set_blip_name(blip, &item.name);
                self.blips.insert(
                    item.key,
                    TrackedBlip {
                        blip,
                        flashing: want_flash,
                        color,
                    },
                );
            }
        }
    }

    /// Submits floating 3D diamond + beacon markers above detected pickups via `scene3d`.
    fn render_3d_markers(&mut self, g: &Game<'_>, now_ms: u64) {
        if !self.enabled || !self.show_markers_3d || self.detected.is_empty() {
            self.clear_3d_markers();
            return;
        }

        // Smooth animation phase without requiring `libm` trig functions:
        // - rotation: 1 full turn every 3.0 seconds
        // - bobbing: smooth parabolic bounce every 1.6 seconds
        let t_spin = ((now_ms % 3000) as f32) / 3000.0;
        let heading = t_spin * core::f32::consts::TAU;

        let t_bob = ((now_ms % 1600) as f32) / 1600.0;
        let u = 2.0 * t_bob - 1.0; // -1..1
        let bob = (1.0 - u * u) * 0.25; // smooth 0.0..0.25 m arch

        let cam = SceneCamera::from_game(g);
        let mut instances: Vec<Instance> = Vec::with_capacity((self.detected.len() * 2).min(MAX_INSTANCES));

        let detected = core::mem::take(&mut self.detected);
        for item in &detected {
            if instances.len() + 2 > MAX_INSTANCES {
                break;
            }
            let color = self.cat_color[item.category.idx()];
            if !self.ensure_marker_mesh(color) {
                continue;
            }
            let is_focused = self.focused_key == Some(item.key);
            // Scale marker gently with distance so far pickups remain easy to spot.
            let dist_scale = (1.0 + item.distance * 0.012).clamp(1.0, 2.8);
            let scale = if is_focused { dist_scale * 1.35 } else { dist_scale };
            let marker_pos = Vec3::new(item.pos.x, item.pos.y, item.pos.z + 0.85 + bob);

            instances.push(
                Instance::new(MARKER_MESH_SLOT_BASE + color as u32, marker_pos, scale).with_heading(heading),
            );
            instances.push(Instance::ground_shadow(
                Vec3::new(item.pos.x, item.pos.y, item.pos.z + 0.03),
                0.45 * scale.min(1.5),
            ));
        }

        self.detected = detected;
        scene3d::submit(&cam, &instances);
        self.markers_active = !instances.is_empty();
    }

    fn tick(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        if !self.enabled {
            self.clear_all_highlights(g);
            return;
        }

        if self.last_scan_ms == 0 || now.saturating_sub(self.last_scan_ms) >= SCAN_INTERVAL_MS {
            self.scan_pickups(g);
            self.sync_blips(g);
            self.last_scan_ms = now;
        }

        self.render_3d_markers(g, now);
    }

    fn force_rescan(&mut self, g: &Game<'_>) {
        self.scan_pickups(g);
        self.sync_blips(g);
        let now = g.now_ms();
        self.last_scan_ms = now;
        self.render_3d_markers(g, now);
    }
}

fn category_description(c: Category) -> &'static str {
    match c {
        Category::Weapons => "Guns, melee weapons, ammo and explosives lying in the world",
        Category::Collectibles => "Collectible items (cards, figurines, relics, souvenirs...)",
        Category::Consumables => "Food, drinks, armour and health items",
        Category::Reading => "Magazines, books, comics and notes",
        Category::Valuables => "Cash, jewellery and other valuables",
        Category::Junk => "Everyday props the game lets you pick up (balls, tools, bottles...). Off by default",
        Category::Unidentified => "Pickups whose item data could not be read",
    }
}

fn short_item_label(model_hash: u64) -> String {
    if model_hash == 0 {
        String::from("Collectible / Pickup")
    } else {
        format!("Pickup {:08X}", (model_hash & 0xFFFF_FFFF) as u32)
    }
}

fn waypoint_nearest(g: &Game<'_>, st: &mut State) -> Result<()> {
    st.force_rescan(g);
    let Some(item) = st.detected.first().cloned() else {
        let _ = g.notify(&format!("No pickups found within {:.0} m", st.radius()));
        return Ok(());
    };
    g.set_waypoint(item.pos)?;
    st.focused_key = Some(item.key);
    st.sync_blips(g);
    let _ = g.notify(&format!("Waypoint set: {} ({:.0} m)", item.name, item.distance));
    Ok(())
}

struct HighlighterMenu {
    state: Rc<RefCell<State>>,
}

impl HighlighterMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let mut st = self.state.borrow_mut();
        st.force_rescan(g);
        st.last_menu_refresh_ms = g.now_ms();
        st.menu_items = st.detected.clone();

        let radius_m = st.radius();
        let count = st.menu_items.len();
        let scene3d_ok = scene3d::is_available();

        let mut rows = Vec::with_capacity(ROW_ITEMS_START + count.max(1));
        rows.push(
            Row::toggle("Highlighting Enabled", st.enabled)
                .description("Master switch for pickup/collectible scanning, blips, and 3D markers"),
        );
        rows.push(
            Row::action("Scan Radius")
                .detail(format!("{radius_m:.0} m"))
                .description("Cycle detection radius: 50 m -> 100 m -> 250 m -> 500 m"),
        );
        rows.push(
            Row::toggle("Minimap Blips", st.show_blips)
                .description("Place colored blips (by category) on the minimap and pause map"),
        );
        rows.push(
            Row::toggle("3D World Markers", st.show_markers_3d && scene3d_ok)
                .detail(if scene3d_ok { "" } else { "unavailable" })
                .description("Draw spinning 3D diamond beacons (colored by category) above nearby pickups"),
        );
        rows.push(
            Row::toggle("Flashing Blips", st.flash_blips)
                .description("Make all highlighted collectible blips pulse on the minimap"),
        );
        rows.push(
            Row::action("Rescan Now")
                .detail(format!("{count} found"))
                .description("Immediately refresh the nearby pickup and collectible scan"),
        );
        rows.push(
            Row::action("Waypoint to Nearest")
                .detail(
                    st.menu_items
                        .first()
                        .map(|it| format!("{:.0} m", it.distance))
                        .unwrap_or_else(|| String::from("none")),
                )
                .description("Set the map GPS route to the closest detected pickup"),
        );
        let on_count = st.cat_on.iter().filter(|&&b| b).count();
        rows.push(
            Row::submenu("Categories & Colors")
                .detail(format!("{on_count}/{CATEGORY_COUNT} on"))
                .description("Turn each kind of pickup on or off and pick its blip / marker color"),
        );

        if st.menu_items.is_empty() {
            rows.push(
                Row::action(format!("No pickups within {radius_m:.0} m"))
                    .description("Increase Scan Radius or explore the area to find collectibles"),
            );
        } else {
            for (idx, item) in st.menu_items.iter().enumerate() {
                let focus_tag = if st.focused_key == Some(item.key) { " *" } else { "" };
                rows.push(
                    Row::submenu(format!(
                        "#{} {}{}",
                        idx + 1,
                        item.name.clone(),
                        focus_tag
                    ))
                    .detail(format!(
                        "{} · {:.0} m",
                        COLOR_NAMES[st.cat_color[item.category.idx()]],
                        item.distance
                    ))
                    .description(format!(
                        "Coords ({:.1}, {:.1}, {:.1}) — select to Teleport or Set Waypoint",
                        item.pos.x, item.pos.y, item.pos.z
                    )),
                );
            }
        }

        let title = format!("Collectibles ({count} in {radius_m:.0}m)");
        Page::new(PAGE_MAIN, title, rows)
    }

    fn build_item_page(&self, item: &DetectedItem) -> Page {
        let rows = alloc::vec![
            Row::action("Teleport to Item")
                .detail(format!("{:.0} m", item.distance))
                .description("Warp directly above this pickup/collectible"),
            Row::action("Set Map Waypoint")
                .description("Place a GPS waypoint on this pickup/collectible"),
            Row::action("Focus / Pulse Blip")
                .description("Enlarge its 3D marker, pulse its minimap blip, and set waypoint"),
            Row::action("Log Coordinates")
                .detail(format!("{:.0}, {:.0}, {:.0}", item.pos.x, item.pos.y, item.pos.z))
                .description("Write this item's model hash and coordinates to viper.log"),
        ];
        Page::new(
            PAGE_ITEM,
            format!("{} ({:.0} m)", item.name.clone(), item.distance),
            rows,
        )
    }

    fn build_cats_page(&self) -> Page {
        let st = self.state.borrow();
        let mut rows = Vec::with_capacity(CATEGORY_COUNT * 2);
        for c in CATEGORIES {
            let n = st.classified.values().filter(|x| x.category == c).count();
            rows.push(
                Row::toggle(c.label(), st.cat_on[c.idx()])
                    .detail(format!("{n} nearby"))
                    .description(category_description(c)),
            );
            rows.push(
                Row::action(format!("   {} color", c.label()))
                    .detail(COLOR_NAMES[st.cat_color[c.idx()]])
                    .description("Cycle the blip and 3D marker color: Red, Yellow, Green, Blue, Pink, White"),
            );
        }
        Page::new(PAGE_CATS, "Categories & Colors", rows)
    }

    fn refresh_cats(&self, menu: &mut Menu) {
        let refreshed = self.build_cats_page();
        if let Some(p) = menu.page_mut() {
            if p.id == PAGE_CATS {
                p.set_rows(refreshed.rows);
            }
        }
    }

    fn refresh_main(&self, g: &Game<'_>, menu: &mut Menu) {
        let refreshed = self.build_main(g);
        if let Some(p) = menu.page_mut() {
            if p.id == PAGE_MAIN {
                p.title = refreshed.title;
                p.set_rows(refreshed.rows);
            }
        }
    }
}

impl MenuHandler for HighlighterMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let should_refresh = {
            let st = self.state.borrow();
            g.now_ms().saturating_sub(st.last_menu_refresh_ms) >= MENU_REFRESH_MS
        };
        if !should_refresh {
            return;
        }
        let on_main = menu.page().is_some_and(|p| p.id == PAGE_MAIN);
        if on_main {
            self.refresh_main(g, menu);
        } else {
            self.state.borrow_mut().last_menu_refresh_ms = g.now_ms();
        }
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_TOGGLE,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.enabled = on;
                    st.save_settings(g);
                    if on {
                        st.force_rescan(g);
                    } else {
                        st.clear_all_highlights(g);
                    }
                }
                let _ = g.notify(if on {
                    "Collectibles Highlighter: ON"
                } else {
                    "Collectibles Highlighter: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_RADIUS,
            } => {
                let new_r = {
                    let mut st = self.state.borrow_mut();
                    st.radius_idx = (st.radius_idx + 1) % RADIUS_PRESETS.len();
                    st.save_settings(g);
                    st.force_rescan(g);
                    st.radius()
                };
                let _ = g.notify(&format!("Collectibles scan radius: {new_r:.0} m"));
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_BLIPS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.show_blips = on;
                    st.save_settings(g);
                    st.sync_blips(g);
                }
                let _ = g.notify(if on {
                    "Collectibles minimap blips: ON"
                } else {
                    "Collectibles minimap blips: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MARKERS_3D,
                on,
            } => {
                if !scene3d::is_available() {
                    let _ = g.notify("3D world markers require VIctory scene3d support");
                } else {
                    let mut st = self.state.borrow_mut();
                    st.show_markers_3d = on;
                    st.save_settings(g);
                    if on {
                        let now = g.now_ms();
                        st.render_3d_markers(g, now);
                    } else {
                        st.clear_3d_markers();
                    }
                    let _ = g.notify(if on {
                        "3D world markers: ON"
                    } else {
                        "3D world markers: OFF"
                    });
                }
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_FLASH,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.flash_blips = on;
                    st.save_settings(g);
                    st.sync_blips(g);
                }
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_RESCAN,
            } => {
                let (count, rad) = {
                    let mut st = self.state.borrow_mut();
                    st.force_rescan(g);
                    (st.detected.len(), st.radius())
                };
                let _ = g.notify(&format!("Found {count} pickup(s) within {rad:.0} m"));
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_WAYPOINT_NEAREST,
            } => {
                let mut st = self.state.borrow_mut();
                let _ = waypoint_nearest(g, &mut st);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_CATEGORIES,
            } => {
                menu.push(self.build_cats_page());
            }
            Event::Toggled {
                page: PAGE_CATS,
                row,
                on,
            } if row / 2 < CATEGORY_COUNT => {
                let c = CATEGORIES[row / 2];
                {
                    let mut st = self.state.borrow_mut();
                    st.cat_on[c.idx()] = on;
                    st.save_settings(g);
                    if st.enabled {
                        st.force_rescan(g);
                    }
                }
                let _ = g.notify(&format!("{}: {}", c.label(), if on { "ON" } else { "OFF" }));
                self.refresh_cats(menu);
            }
            Event::Selected {
                page: PAGE_CATS,
                row,
            } if row / 2 < CATEGORY_COUNT && row % 2 == 1 => {
                let c = CATEGORIES[row / 2];
                let color = {
                    let mut st = self.state.borrow_mut();
                    let i = c.idx();
                    st.cat_color[i] = (st.cat_color[i] + 1) % COLOR_COUNT;
                    st.save_settings(g);
                    if st.enabled {
                        st.force_rescan(g);
                    }
                    st.cat_color[i]
                };
                let _ = g.notify(&format!("{} color: {}", c.label(), COLOR_NAMES[color]));
                self.refresh_cats(menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row,
            } if row >= ROW_ITEMS_START => {
                let item_opt = self
                    .state
                    .borrow()
                    .menu_items
                    .get(row - ROW_ITEMS_START)
                    .cloned();
                if let Some(item) = item_opt {
                    self.state.borrow_mut().open_item = Some(item.clone());
                    menu.push(self.build_item_page(&item));
                }
            }
            Event::Selected {
                page: PAGE_ITEM,
                row: ITEM_ROW_TELEPORT,
            } => {
                let item_opt = self.state.borrow().open_item.clone();
                if let Some(item) = item_opt {
                    let target = Vec3::new(item.pos.x, item.pos.y, item.pos.z + 1.0);
                    if let Ok(me) = g.player() {
                        me.teleport(target)?;
                        let _ = g.notify(&format!(
                            "Teleported to {}",
                            item.name.clone()
                        ));
                    }
                    menu.close();
                }
            }
            Event::Selected {
                page: PAGE_ITEM,
                row: ITEM_ROW_WAYPOINT,
            } => {
                let item_opt = self.state.borrow().open_item.clone();
                if let Some(item) = item_opt {
                    g.set_waypoint(item.pos)?;
                    let _ = g.notify(&format!(
                        "Waypoint set to {} ({:.0} m)",
                        item.name.clone(),
                        item.distance
                    ));
                }
            }
            Event::Selected {
                page: PAGE_ITEM,
                row: ITEM_ROW_FOCUS,
            } => {
                let item_opt = self.state.borrow().open_item.clone();
                if let Some(item) = item_opt {
                    {
                        let mut st = self.state.borrow_mut();
                        st.focused_key = Some(item.key);
                        st.sync_blips(g);
                    }
                    let _ = g.set_waypoint(item.pos);
                    let _ = g.notify(&format!(
                        "Focused {} — pulsing on minimap",
                        item.name.clone()
                    ));
                }
            }
            Event::Selected {
                page: PAGE_ITEM,
                row: ITEM_ROW_LOG,
            } => {
                let item_opt = self.state.borrow().open_item.clone();
                if let Some(item) = item_opt {
                    viper::log!(
                        "collectibles-highlighter: {} [{}] item={:#010x} model={:#018x} pos=({:.2}, {:.2}, {:.2}) dist={:.1}m",
                        item.name.clone(),
                        item.category.label(),
                        item.item_hash,
                        item.model_hash,
                        item.pos.x,
                        item.pos.y,
                        item.pos.z,
                        item.distance
                    );
                    let _ = g.notify("Logged pickup coordinates to viper.log");
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Procedurally builds a compact, valid glTF 2.0 `.glb` mesh for the 3D world marker:
/// a faceted golden octahedron diamond with a slim vertical light-beacon spire.
fn build_marker_glb(color: usize) -> Vec<u8> {
    let mut pos: Vec<u8> = Vec::new();
    let mut nrm: Vec<u8> = Vec::new();
    let mut col: Vec<u8> = Vec::new();
    let mut tris: Vec<u16> = Vec::new();
    let mut mn = [f32::MAX; 3];
    let mut mx = [f32::MIN; 3];

    let mut push_tri = |a: [f32; 3], b: [f32; 3], c: [f32; 3], rgba: [f32; 4]| {
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cr = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        let len_sq = cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2];
        // Fast approximate inverse sqrt via Newton-Raphson (no `libm::sqrtf` needed).
        let n = if len_sq > 1e-12 {
            let inv = inv_sqrt(len_sq);
            [cr[0] * inv, cr[1] * inv, cr[2] * inv]
        } else {
            [0.0, 1.0, 0.0]
        };

        let base = (pos.len() / 12) as u16;
        for v in [a, b, c] {
            for k in 0..3 {
                mn[k] = mn[k].min(v[k]);
                mx[k] = mx[k].max(v[k]);
                pos.extend_from_slice(&v[k].to_le_bytes());
                nrm.extend_from_slice(&n[k].to_le_bytes());
            }
            for k in 0..4 {
                col.extend_from_slice(&rgba[k].to_le_bytes());
            }
        }
        tris.extend_from_slice(&[base, base + 1, base + 2]);
    };

    // glTF Y-up coordinate space (`scene3d` maps Y-up to GTA Z-up).
    // 1) Golden diamond octahedron centered at Y = 0.0 (radius 0.28 m, height 0.72 m).
    let [gold_hi, gold_lo, beam_col] = COLOR_RGBA[color.min(COLOR_COUNT - 1)];
    let top = [0.0, 0.36, 0.0];
    let bot = [0.0, -0.36, 0.0];
    let ring = [
        [0.26, 0.0, 0.0],
        [0.0, 0.0, 0.26],
        [-0.26, 0.0, 0.0],
        [0.0, 0.0, -0.26],
    ];
    for i in 0..4 {
        let p0 = ring[i];
        let p1 = ring[(i + 1) % 4];
        push_tri(top, p1, p0, gold_hi);
        push_tri(bot, p0, p1, gold_lo);
    }

    // 2) Slim glowing vertical beacon spire above the diamond (Y = 0.42..2.20 m).
    let s = 0.045;
    let y0 = 0.42;
    let y1 = 2.20;
    let b_ring = [
        [s, y0, s],
        [-s, y0, s],
        [-s, y0, -s],
        [s, y0, -s],
    ];
    let t_ring = [
        [s * 0.4, y1, s * 0.4],
        [-s * 0.4, y1, s * 0.4],
        [-s * 0.4, y1, -s * 0.4],
        [s * 0.4, y1, -s * 0.4],
    ];
    for i in 0..4 {
        let j = (i + 1) % 4;
        push_tri(b_ring[i], b_ring[j], t_ring[j], beam_col);
        push_tri(b_ring[i], t_ring[j], t_ring[i], beam_col);
    }

    let n_verts = pos.len() / 12;
    write_glb(&pos, &nrm, &col, &tris, n_verts, mn, mx)
}

/// Pure-Rust `1.0 / sqrt(x)` (Quake-style bit seed + 2 Newton iterations) for `#![no_std]`.
fn inv_sqrt(x: f32) -> f32 {
    let half = 0.5 * x;
    let mut y = f32::from_bits(0x5F37_59DF - (x.to_bits() >> 1));
    y = y * (1.5 - half * y * y);
    y = y * (1.5 - half * y * y);
    y
}

fn write_glb(
    pos: &[u8],
    nrm: &[u8],
    col: &[u8],
    tris: &[u16],
    n: usize,
    mn: [f32; 3],
    mx: [f32; 3],
) -> Vec<u8> {
    let mut idx = Vec::with_capacity(tris.len() * 2 + 4);
    for &t in tris {
        idx.extend_from_slice(&t.to_le_bytes());
    }
    while idx.len() % 4 != 0 {
        idx.push(0);
    }

    let mut bin = Vec::with_capacity(idx.len() + pos.len() + nrm.len() + col.len() + 4);
    let off_idx = 0usize;
    bin.extend_from_slice(&idx);
    let off_pos = bin.len();
    bin.extend_from_slice(pos);
    let off_nrm = bin.len();
    bin.extend_from_slice(nrm);
    let off_col = bin.len();
    bin.extend_from_slice(col);

    let json = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0","generator":"viper collectibles-highlighter"}},"scene":0,"scenes":[{{"nodes":[0]}}],"#,
            r#""nodes":[{{"mesh":0}}],"#,
            r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":1,"NORMAL":2,"COLOR_0":3}},"indices":0,"material":0,"mode":4}}]}}],"#,
            r#""materials":[{{"pbrMetallicRoughness":{{"baseColorFactor":[1,1,1,1],"metallicFactor":0.15,"roughnessFactor":0.25}},"doubleSided":true}}],"#,
            r#""buffers":[{{"byteLength":{}}}],"#,
            r#""bufferViews":[{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34963}},{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}},{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}},{{"buffer":0,"byteOffset":{},"byteLength":{},"target":34962}}],"#,
            r#""accessors":[{{"bufferView":0,"componentType":5123,"count":{},"type":"SCALAR"}},{{"bufferView":1,"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}},{{"bufferView":2,"componentType":5126,"count":{},"type":"VEC3"}},{{"bufferView":3,"componentType":5126,"count":{},"type":"VEC4"}}]}}"#
        ),
        bin.len(),
        off_idx,
        tris.len() * 2,
        off_pos,
        pos.len(),
        off_nrm,
        nrm.len(),
        off_col,
        col.len(),
        tris.len(),
        n,
        mn[0],
        mn[1],
        mn[2],
        mx[0],
        mx[1],
        mx[2],
        n,
        n
    );

    let mut jb = json.into_bytes();
    while jb.len() % 4 != 0 {
        jb.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let total = 12 + 8 + jb.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(jb.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&jb);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

fn register(m: &mut Mod) {
    viper::log!("collectibles-highlighter v{MOD_VERSION} loaded");
    m.author("VIper")
        .description("Highlights nearby pickups and collectibles with 3D world beacons, minimap blips, and an F10 locator menu");

    let state = Rc::new(RefCell::new(State::new()));

    let s_start = Rc::clone(&state);
    m.on_start(move |g| {
        {
            let mut st = s_start.borrow_mut();
            st.load_settings(g);
            if st.enabled {
                st.force_rescan(g);
            }
        }

        let s_tick = Rc::clone(&s_start);
        let id = g.every(TICK_INTERVAL_MS, move |g| {
            s_tick.borrow_mut().tick(g);
            Ok(Flow::Continue)
        });
        s_start.borrow_mut().tick_task = Some(id);
        Ok(())
    });

    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        let mut st = s_unload.borrow_mut();
        if let Some(id) = st.tick_task.take() {
            g.cancel(id);
        }
        st.clear_all_highlights(g);
        Ok(())
    });

    let s_toggle = Rc::clone(&state);
    m.unbound_action("toggle_highlight", move |g| {
        let on = {
            let mut st = s_toggle.borrow_mut();
            st.enabled = !st.enabled;
            st.save_settings(g);
            if st.enabled {
                st.force_rescan(g);
            } else {
                st.clear_all_highlights(g);
            }
            st.enabled
        };
        let _ = g.notify(if on {
            "Collectibles Highlighter: ON"
        } else {
            "Collectibles Highlighter: OFF"
        });
        Ok(())
    });

    let s_rad = Rc::clone(&state);
    m.unbound_action("cycle_radius", move |g| {
        let new_r = {
            let mut st = s_rad.borrow_mut();
            st.radius_idx = (st.radius_idx + 1) % RADIUS_PRESETS.len();
            st.save_settings(g);
            if st.enabled {
                st.force_rescan(g);
            }
            st.radius()
        };
        let _ = g.notify(&format!("Collectibles scan radius: {new_r:.0} m"));
        Ok(())
    });

    let s_wp = Rc::clone(&state);
    m.unbound_action("waypoint_nearest", move |g| {
        waypoint_nearest(g, &mut s_wp.borrow_mut())
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F10, HighlighterMenu { state: s_menu });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_by_game_item_data() {
        let cons = Some(0x1111_1111);
        assert_eq!(classify_item(1, true, 0, cons, "Shovel"), Category::Weapons);
        assert_eq!(classify_item(Item::CURRENCY_CASH.hash(), false, 0, cons, ""), Category::Valuables);
        assert_eq!(classify_item(2, false, 0x2222, cons, "Pistol Ammo"), Category::Weapons);
        assert_eq!(classify_item(3, false, 0x2222, cons, "Fishing Magazine"), Category::Reading);
        assert_eq!(classify_item(4, false, 0x2222, cons, "Gold Necklace"), Category::Valuables);
        assert_eq!(classify_item(5, false, 0x2222, cons, "Trading Card"), Category::Collectibles);
        assert_eq!(classify_item(6, false, 0x1111_1111, cons, "Something"), Category::Consumables);
        assert_eq!(classify_item(7, false, 0x2222, cons, "Beer"), Category::Consumables);
        assert_eq!(classify_item(8, false, 0x2222, cons, "Basketball"), Category::Junk);
    }

    #[test]
    fn defaults_hide_only_junk() {
        for c in CATEGORIES {
            assert_eq!(c.default_on(), c != Category::Junk);
        }
        assert_eq!(Category::Weapons.default_color(), COLOR_RED);
        assert_eq!(Category::Collectibles.default_color(), COLOR_YELLOW);
        assert_eq!(Category::Consumables.default_color(), COLOR_GREEN);
        assert_eq!(Category::Reading.default_color(), COLOR_BLUE);
    }

    #[test]
    fn marker_glb_per_color_is_valid() {
        for c in 0..COLOR_COUNT {
            let glb = build_marker_glb(c);
            assert_eq!(&glb[0..4], b"glTF");
            assert_eq!(u32::from_le_bytes([glb[8], glb[9], glb[10], glb[11]]) as usize, glb.len());
        }
    }
}
