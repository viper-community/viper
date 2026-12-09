//! Safehouses: use the story safehouses, motels, enterable houses, and Chapter 4 Hotel (Suite 701)
//! as your own.
//!
//! Shift+Home opens the menu. Every known house is listed (nearest first); open one to claim it,
//! go there or put a waypoint on it. A claimed house:
//!
//! - gets a map blip (switch them off in the menu);
//! - lets you **Sleep & save** within 30 m of it (or 3 m of its bed, once you record one): the
//!   clock moves 8 hours on, you are healed and the game autosaves;
//! - provides **Wardrobe / Outfit**, **Heal & Refill**, and **Clear Interior NPCs** amenities;
//! - keeps a **driveway car**: park a car near it and pick "Park this car here". From then on,
//!   coming within 120 m puts that car back on the spot when it isn't there.
//!
//! **Chapter 4 Hotel (Suite 701)** is claimed by default so it works even in Chapter 5 when the
//! native lobby elevators, Suite 701 front door, and interior bed/wardrobe triggers are disabled:
//! - Walk up to Ground Floor Elevator A or B, the 7th floor hallway door, or the inside entrance
//!   of Suite 701 and press the Context/Interact key (`E` / D-Pad Right) to warp between the lobby
//!   and Suite 701, or use the Safehouses menu ("Take Elevator to Lobby" / fast travel).
//!
//! Houses that aren't in the list can be added where you stand ("Add this spot as a safehouse"),
//! and "Log coordinates" writes every custom house, bed and driveway to `viper.log` in a form that
//! can be pasted into `houses.txt` (in the mod's folder: `name x y z` per line), so mapped houses
//! can be shared. Everything else is kept in the mod's store between sessions.
//!
//! Console commands (with the console mod): `safe_list`, `safe_sleep`, `safe_go name`,
//! `safe_heal`, `safe_clear`, `safe_suite`, `safe_lobby`.

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::appearance::{Item, Outfit};
use viper::controls;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Args, Blip, BlipType, Chord, Error, Flow, Game, Key, Mod, Model, Result, Vec3};

const HOTEL_SUITE_ID: &str = "ch4_hotel_suite_701";
const HOTEL_LOBBY_ID: &str = "ch4_hotel_lobby";

/// Verified in-game coordinates for Chapter 4 Hotel (Suite 701).
const HOTEL_ELEVATOR_A: Vec3 = Vec3::new(1945.09, 1586.60, 4.54);
const HOTEL_ELEVATOR_B: Vec3 = Vec3::new(1987.31, 1588.54, 4.54);
const HOTEL_HALLWAY_DOOR: Vec3 = Vec3::new(1999.33, 1585.46, 25.72);
const HOTEL_SUITE_701: Vec3 = Vec3::new(2001.47, 1588.82, 25.72);

/// Interiors the game has for safehouses, motels and houses (interior position, not the door).
const BUILT_IN: &[(&str, &str, f32, f32, f32)] = &[
    (HOTEL_SUITE_ID, "Ch.4 Hotel - Suite 701", HOTEL_SUITE_701.x, HOTEL_SUITE_701.y, HOTEL_SUITE_701.z),
    (HOTEL_LOBBY_ID, "Ch.4 Hotel - Lobby", HOTEL_ELEVATOR_B.x, HOTEL_ELEVATOR_B.y, HOTEL_ELEVATOR_B.z),
    ("jason_house", "Jason's House", -2351.63, -5522.83, 8.42),
    ("watson_bay_1", "Watson Bay Safehouse", -2202.06, -5238.58, 3.50),
    ("watson_bay_2", "Watson Bay Safehouse (2)", -4582.70, -2945.79, 2.40),
    ("raul_houseboat", "Raul's Houseboat", -785.47, -1984.69, 1.31),
    ("kingfishers", "Kingfishers Stilt House", 79.04, -3049.01, 2.40),
    ("lake_view", "Lake View Cabin", -2019.21, 7045.94, 41.80),
    ("abandoned_cabin", "Abandoned Cabin", -4536.23, -2379.90, 2.92),
    ("winery_house", "Hillside Winery House", -3866.96, 5318.86, 56.51),
    ("ardler", "Ardler House", 1438.60, 2111.10, 5.00),
    ("calder", "Calder House", 1840.19, 347.09, 3.90),
    ("private_res", "Private Residence", -773.90, 1138.60, 3.10),
    ("house_ky34", "Residential House (Key Lento)", -2214.50, -5454.20, 3.60),
    ("house_ss42", "Residential House (Southside)", -1356.46, -726.73, 4.48),
    ("house_tw2", "Residential House (west coast)", -2799.80, -3328.70, 4.60),
    ("house_tw5", "Residential House (north)", -1419.20, 2989.10, 14.80),
    ("big_day", "Big Day Motel", -2787.20, 4519.99, 24.24),
    ("grayson", "Grayson Motel", -4238.50, 7337.77, 51.92),
    ("manatee", "Manatee Motel", -3018.10, -4118.74, 2.90),
    ("plaza_island", "Plaza Island Motel", -5151.67, -3125.22, 3.90),
    ("starlet", "Starlet Motel", -5338.86, 3504.67, 67.00),
    ("sunlite", "Sunlite Motel", 1914.70, 415.46, 7.72),
    ("sunrise", "Sunrise Motel", -947.42, -930.32, 3.20),
    ("velvet_palm", "Velvet Palm Motel", -1139.60, -971.80, 2.40),
];

const SLEEP_NEAR_HOUSE: f32 = 30.0;
const SLEEP_NEAR_BED: f32 = 3.0;
const DRIVEWAY_NEAR: f32 = 60.0;
const RESPAWN_RADIUS: f32 = 120.0;
const LEAVE_RADIUS: f32 = 250.0;
const CLEAR_NPC_RADIUS: f32 = 25.0;
const CLEAR_NPC_MAX_DZ: f32 = 4.0;
const SLEEP_HOURS: u32 = 8;

const ELEVATOR_RADIUS: f32 = 3.5;
const HALLWAY_DOOR_RADIUS: f32 = 2.5;
const SUITE_EXIT_RADIUS: f32 = 2.5;
const WARP_COOLDOWN_MS: u64 = 2500;

const PAGE_MAIN: u32 = 1;
const PAGE_HOUSE: u32 = 2;
const PAGE_WARDROBE: u32 = 3;
const PAGE_CLOTHES: u32 = 4;

// Main page rows before the house list.
const ROW_SLEEP: usize = 0;
const ROW_WARDROBE: usize = 1;
const ROW_HEAL: usize = 2;
const ROW_CLEAR_NPCS: usize = 3;
const ROW_ELEVATOR: usize = 4;
const ROW_PARK: usize = 5;
const ROW_BED: usize = 6;
const ROW_ADD: usize = 7;
const ROW_BLIPS: usize = 8;
const ROW_PROMPTS: usize = 9;
const ROW_LOG: usize = 10;
const ROW_HOUSES: usize = 11;

// House page rows.
const H_CLAIM: usize = 0;
const H_GO: usize = 1;
const H_WAYPOINT: usize = 2;
const H_CLEAR_CAR: usize = 3;
const H_CLEAR_BED: usize = 4;
const H_REMOVE: usize = 5;

// Wardrobe page rows.
const W_CLOTHES: usize = 0;
const W_SAVE_1: usize = 1;
const W_WEAR_1: usize = 2;
const W_SAVE_2: usize = 3;
const W_WEAR_2: usize = 4;
const W_SAVE_3: usize = 5;
const W_WEAR_3: usize = 6;

#[derive(Clone)]
struct House {
    id: String,
    name: String,
    at: Vec3,
    custom: bool,
}

#[derive(Clone, Copy)]
struct Driveway {
    model: u64,
    at: Vec3,
    heading: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WarpZone {
    LobbyElevatorA,
    LobbyElevatorB,
    HallwayDoor,
    SuiteExit,
}

impl WarpZone {
    fn label(self) -> &'static str {
        match self {
            WarpZone::LobbyElevatorA => "Lobby Elevator A",
            WarpZone::LobbyElevatorB => "Lobby Elevator B",
            WarpZone::HallwayDoor => "7th Floor Hallway Door",
            WarpZone::SuiteExit => "Suite 701 Exit",
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            WarpZone::LobbyElevatorA | WarpZone::LobbyElevatorB => {
                "Press [E] or D-Pad Right to take elevator to Suite 701"
            }
            WarpZone::HallwayDoor => "Press [E] or D-Pad Right to enter Suite 701",
            WarpZone::SuiteExit => "Press [E] or D-Pad Right to take elevator to Lobby",
        }
    }

    fn destination(self) -> Vec3 {
        match self {
            WarpZone::LobbyElevatorA | WarpZone::LobbyElevatorB | WarpZone::HallwayDoor => {
                HOTEL_SUITE_701
            }
            WarpZone::SuiteExit => HOTEL_ELEVATOR_B,
        }
    }

    fn arrived_msg(self) -> &'static str {
        match self {
            WarpZone::LobbyElevatorA | WarpZone::LobbyElevatorB => {
                "Arrived at Ch.4 Hotel - Suite 701"
            }
            WarpZone::HallwayDoor => "Entered Ch.4 Hotel - Suite 701",
            WarpZone::SuiteExit => "Took elevator to Ch.4 Hotel - Lobby",
        }
    }
}

#[derive(Default)]
struct State {
    /// Houses shown on the main page, in row order (nearest first when the page was built).
    listed: Vec<House>,
    /// The house whose page is open.
    open: Option<House>,
    /// Blips we placed, so they can be removed.
    blips: Vec<Blip>,
    /// Driveway cars spawned this visit, by house id (true = already put back this visit).
    visited: Vec<(String, bool)>,
    /// Whether the Safehouses menu is currently open.
    menu_open: bool,
    /// Currently active proximity warp zone (for HUD prompt management).
    active_zone: Option<WarpZone>,
    /// Edge-detection state for the polled Keyboard E / Controller Context interact inputs.
    interact_was_down: bool,
    /// Timestamp (ms) of the last proximity warp to prevent bounce-back.
    last_warp_ms: u64,
    /// Snapshot of what the player wore when opening the Clothes subpage.
    wardrobe_before: Option<Outfit>,
    /// Items currently listed on the Clothes subpage.
    wardrobe_items: Vec<Item>,
}

type Shared = Rc<RefCell<State>>;

viper::register!(register);

fn register(m: &mut Mod) {
    m.author("VIper").description(
        "Claim safehouses, motels, houses & Ch.4 Hotel Suite 701: sleep & save, wardrobe, heal/refill, NPC clearing, elevator warps, driveway cars",
    );
    let state: Shared = Rc::new(RefCell::new(State::default()));

    let s = state.clone();
    m.on_start(move |g| {
        let added = import_file(g);
        viper::log!(
            "safehouses: {} house(s), {} claimed{}",
            houses(g).len(),
            houses(g).iter().filter(|h| owned(g, &h.id)).count(),
            if added > 0 { format!(", {added} added from houses.txt") } else { String::new() }
        );
        refresh_blips(g, &s);

        let s_drive = s.clone();
        g.every(2000, move |g| {
            driveway_tick(g, &s_drive);
            Ok(Flow::Continue)
        });

        let s_prox = s.clone();
        g.every(30, move |g| {
            proximity_tick(g, &s_prox);
            Ok(Flow::Continue)
        });

        Ok(())
    });

    let s = state.clone();
    m.on_unload(move |g| {
        clear_blips(g, &s);
        let mut st = s.borrow_mut();
        if st.active_zone.take().is_some() {
            let _ = g.clear_help_text();
        }
        if let Some(o) = st.wardrobe_before.take() {
            o.release(g);
        }
        st.wardrobe_items.clear();
        Ok(())
    });

    let s_interact = state.clone();
    m.action("hotel_interact", Key::E, move |g| {
        try_proximity_warp(g, &s_interact, "Key::E");
        Ok(())
    });

    m.menu(Chord::new(Key::Home).shift(), SafeMenu { state: state.clone() });

    m.command("safe_list", "the houses and which are claimed", |g, _| {
        let list: Vec<String> = houses(g)
            .into_iter()
            .map(|h| format!("{}{}", h.name, if owned(g, &h.id) { " (claimed)" } else { "" }))
            .collect();
        Ok(Args::new().with(list.join(", ")))
    });
    m.command("safe_sleep", "sleep & save at a claimed house nearby", |g, _| {
        sleep(g)?;
        Ok(Args::new().with("slept"))
    });
    m.command("safe_heal", "heal to full health and refill all weapon ammo", |g, _| {
        heal_and_refill(g)?;
        Ok(Args::new().with("healed"))
    });
    m.command("safe_clear", "clear interior NPCs on your floor", |g, _| {
        let n = clear_interior_npcs(g)?;
        Ok(Args::new().with(format!("cleared {n} NPCs")))
    });
    m.command("safe_suite", "warp inside Ch.4 Hotel Suite 701", |g, _| {
        g.player()?.teleport(HOTEL_SUITE_701)?;
        let _ = g.notify("Warped to Ch.4 Hotel - Suite 701");
        Ok(Args::new().with("at Ch.4 Hotel - Suite 701"))
    });
    m.command("safe_lobby", "take elevator to Ch.4 Hotel Lobby", |g, _| {
        g.player()?.teleport(HOTEL_ELEVATOR_B)?;
        let _ = g.notify("Took elevator to Ch.4 Hotel - Lobby");
        Ok(Args::new().with("at Ch.4 Hotel - Lobby"))
    });
    m.command("safe_go", "name: teleport to a house", |g, a| {
        let want = a.str(0).ok_or(Error::InvalidArgument("safe_go name"))?.to_lowercase();
        let h = houses(g)
            .into_iter()
            .find(|h| h.id == want || h.name.to_lowercase().contains(&want))
            .ok_or(Error::NotFound)?;
        g.player()?.teleport(h.at)?;
        Ok(Args::new().with(format!("at {}", h.name)))
    });
}

// ---- data ------------------------------------------------------------------------------------

fn houses(g: &Game) -> Vec<House> {
    let mut out: Vec<House> = BUILT_IN
        .iter()
        .map(|&(id, name, x, y, z)| House { id: id.to_string(), name: name.to_string(), at: Vec3::new(x, y, z), custom: false })
        .collect();
    for (id, v) in g.store().with_prefix("house.") {
        // "x y z name with spaces"
        let mut w = v.splitn(4, ' ');
        let (Some(x), Some(y), Some(z)) = (w.next(), w.next(), w.next()) else { continue };
        let (Ok(x), Ok(y), Ok(z)) = (x.parse::<f32>(), y.parse::<f32>(), z.parse::<f32>()) else { continue };
        let name = w.next().unwrap_or(&id).to_string();
        out.push(House { id, name, at: Vec3::new(x, y, z), custom: true });
    }
    out
}

fn owned(g: &Game, id: &str) -> bool {
    g.store().get_bool(&format!("owned.{id}")).unwrap_or(id == HOTEL_SUITE_ID)
}

fn prompts_on(g: &Game) -> bool {
    g.store().get_bool("hotel_prompts").unwrap_or(true)
}

fn bed(g: &Game, id: &str) -> Option<Vec3> {
    g.store().get_vec3(&format!("bed.{id}"))
}

fn driveway(g: &Game, id: &str) -> Option<Driveway> {
    let v = g.store().get(&format!("drive.{id}"))?;
    let w: Vec<&str> = v.split_whitespace().collect();
    let [m, x, y, z, h] = w[..] else { return None };
    let model = u64::from_str_radix(m.trim_start_matches("0x"), 16).ok()?;
    Some(Driveway {
        model,
        at: Vec3::new(x.parse().ok()?, y.parse().ok()?, z.parse().ok()?),
        heading: h.parse().ok()?,
    })
}

/// The claimed house nearest to `at` within `radius`, if any.
fn nearest_owned(g: &Game, at: Vec3, radius: f32) -> Option<House> {
    nearest(g, at, radius, true)
}

fn nearest(g: &Game, at: Vec3, radius: f32, only_owned: bool) -> Option<House> {
    houses(g)
        .into_iter()
        .filter(|h| !only_owned || owned(g, &h.id))
        .map(|h| (h.at.distance(at), h))
        .filter(|(d, _)| *d <= radius)
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal))
        .map(|(_, h)| h)
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() { "house".to_string() } else { s }
}

fn add_custom(g: &Game, name: &str, at: Vec3) -> Result<String> {
    let base = format!("custom_{}", slug(name));
    let have = houses(g);
    let id = (1..)
        .map(|i| if i == 1 { base.clone() } else { format!("{base}_{i}") })
        .find(|id| !have.iter().any(|h| &h.id == id))
        .unwrap_or(base);
    g.store().set(&format!("house.{id}"), format!("{:.2} {:.2} {:.2} {}", at.x, at.y, at.z, name))?;
    Ok(id)
}

/// Adds the houses in `houses.txt` (`name x y z`, name without spaces or with `_`) not known yet.
fn import_file(g: &Game) -> usize {
    let Ok(text) = g.read_mod_text("houses.txt") else { return 0 };
    let known = houses(g);
    let mut added = 0;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() < 4 {
            continue;
        }
        let n = w.len();
        let (Ok(x), Ok(y), Ok(z)) = (w[n - 3].parse::<f32>(), w[n - 2].parse::<f32>(), w[n - 1].parse::<f32>()) else { continue };
        let name = w[..n - 3].join(" ").replace('_', " ");
        let at = Vec3::new(x, y, z);
        if known.iter().any(|h| h.at.distance(at) < 5.0) {
            continue;
        }
        if add_custom(g, &name, at).is_ok() {
            added += 1;
        }
    }
    added
}

// ---- wardrobe persistence --------------------------------------------------------------------

fn outfit_slot_items(g: &Game, slot: u8) -> Vec<Item> {
    let Some(raw) = g.store().get(&format!("outfit.slot{slot}")) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in raw.split(',').filter(|s| !s.is_empty()) {
        let Some((h, v)) = entry.split_once(':') else { continue };
        let (Ok(hash), Ok(variant)) = (u32::from_str_radix(h, 16), u32::from_str_radix(v, 16)) else {
            continue;
        };
        items.push(Item { hash, variant });
    }
    items
}

fn save_outfit_slot(g: &Game, slot: u8) -> Result<()> {
    let me = g.player()?;
    let o = Outfit::of(g, &me)?;
    let items = o.items(g);
    o.release(g);
    if items.is_empty() {
        return Err(Error::Refused("no outfit items found on player"));
    }
    let encoded: Vec<String> = items.iter().map(|i| format!("{:x}:{:x}", i.hash, i.variant)).collect();
    g.store().set(&format!("outfit.slot{slot}"), encoded.join(","))?;
    viper::log!("safehouses: saved outfit slot {slot} ({} items)", items.len());
    g.notify(&format!("Saved outfit to Wardrobe Slot {slot} ({} items)", items.len()))
}

fn wear_outfit_slot(g: &Game, slot: u8) -> Result<()> {
    let items = outfit_slot_items(g, slot);
    if items.is_empty() {
        return g.notify(&format!("Wardrobe Slot {slot} is empty (save an outfit first)"));
    }
    let me = g.player()?;
    let o = Outfit::new(g)?;
    for item in items {
        let _ = o.add(g, item);
    }
    if o.items(g).is_empty() {
        o.release(g);
        return Err(Error::Refused("saved outfit items don't fit this character"));
    }
    let msg = format!("Wearing Wardrobe Slot {slot}");
    let res = o.apply(g, &me, move |g, r| {
        o.release(g);
        match r {
            Ok(()) => g.notify(&msg),
            Err(e) => g.notify(&format!("Wardrobe error: {e}")),
        }
    });
    if res.is_err() {
        o.release(g);
    }
    res
}

// ---- actions -----------------------------------------------------------------------------------

fn sleep(g: &Game) -> Result<()> {
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        return Err(Error::Refused("get out of the vehicle to sleep"));
    }
    let here = me.position()?;
    let house = nearest_owned(g, here, SLEEP_NEAR_HOUSE)
        .or_else(|| {
            houses(g)
                .into_iter()
                .find(|h| owned(g, &h.id) && bed(g, &h.id).is_some_and(|b| b.distance(here) <= SLEEP_NEAR_BED))
        })
        .ok_or(Error::Refused("no claimed safehouse here (claim one in the menu)"))?;
    let (h, m) = g.clock();
    g.set_clock((h + SLEEP_HOURS) % 24, m)?;
    let _ = me.heal();
    let saved = viper::stats::autosave(g);
    viper::log!(
        "safehouses: slept at {} ({h:02}:{m:02} -> {:02}:{m:02}), save {}",
        house.name,
        (h + SLEEP_HOURS) % 24,
        if saved.is_ok() { "started" } else { "refused" }
    );
    g.notify(&match saved {
        Ok(()) => format!("Slept at {}. Game saved.", house.name),
        Err(_) => format!("Slept at {}. The game can't save right now.", house.name),
    })
}

fn heal_and_refill(g: &Game) -> Result<()> {
    let me = g.player()?;
    let _ = me.heal();
    let mut refilled = 0u32;
    for w in g.weapons() {
        let w = w.weapon;
        if w == viper::weapons::HANDS || me.has_weapon(w) != Ok(true) {
            continue;
        }
        if let (Ok(max), Ok(Some(_))) = (me.max_ammo(w), me.ammo_type(w)) {
            if me.set_ammo(w, max).is_ok() {
                refilled += 1;
            }
        }
    }
    if let Ok(Some(w)) = me.weapon_in_hand() {
        let _ = me.fill_clip(w);
    }
    viper::log!("safehouses: healed player & refilled {refilled} weapon(s)");
    g.notify(&format!("Healed & refilled {refilled} weapon(s)"))
}

fn clear_interior_npcs(g: &Game) -> Result<u32> {
    let me = g.player()?;
    let here = me.position()?;
    let mut removed = 0u32;
    for ped in g.nearby_peds(CLEAR_NPC_RADIUS)? {
        let Ok(pos) = ped.position() else { continue };
        if (pos.z - here.z).abs() > CLEAR_NPC_MAX_DZ {
            continue;
        }
        if ped.delete().is_ok() {
            removed += 1;
        }
    }
    viper::log!("safehouses: cleared {removed} interior NPC(s)");
    let _ = g.notify(&if removed == 0 {
        "No interior NPCs nearby".to_string()
    } else {
        format!("Cleared {removed} interior NPC(s)")
    });
    Ok(removed)
}

fn park_here(g: &Game) -> Result<()> {
    let me = g.player()?;
    let car = me.vehicle()?.ok_or(Error::Refused("drive the car you want to keep onto the spot first"))?;
    let at = car.position()?;
    let house = nearest_owned(g, at, DRIVEWAY_NEAR).ok_or(Error::Refused("no claimed safehouse within 60 m"))?;
    let model = car.model()?.hash();
    let heading = car.heading()?;
    g.store().set(&format!("drive.{}", house.id), format!("{model:x} {:.2} {:.2} {:.2} {heading:.4}", at.x, at.y, at.z))?;
    viper::log!("safehouses: driveway car for {}: model {model:#x} at ({:.2}, {:.2}, {:.2}) heading {heading:.3}", house.name, at.x, at.y, at.z);
    g.notify(&format!("This car now stays at {}", house.name))
}

fn record_bed(g: &Game) -> Result<()> {
    let at = g.player()?.position()?;
    let house = nearest_owned(g, at, DRIVEWAY_NEAR).ok_or(Error::Refused("no claimed safehouse within 60 m"))?;
    g.store().set_vec3(&format!("bed.{}", house.id), at)?;
    viper::log!("safehouses: bed for {} at ({:.2}, {:.2}, {:.2})", house.name, at.x, at.y, at.z);
    g.notify(&format!("Bed recorded for {}", house.name))
}

fn log_coordinates(g: &Game) -> Result<()> {
    viper::log!("safehouses: ---- houses.txt (custom houses) ----");
    for h in houses(g).iter().filter(|h| h.custom) {
        viper::log!("{} {:.2} {:.2} {:.2}", h.name.replace(' ', "_"), h.at.x, h.at.y, h.at.z);
    }
    viper::log!("safehouses: ---- beds and driveways ----");
    for h in houses(g) {
        if let Some(b) = bed(g, &h.id) {
            viper::log!("bed {} {:.2} {:.2} {:.2}", h.name.replace(' ', "_"), b.x, b.y, b.z);
        }
        if let Some(d) = driveway(g, &h.id) {
            viper::log!("driveway {} {:.2} {:.2} {:.2} heading {:.3}", h.name.replace(' ', "_"), d.at.x, d.at.y, d.at.z, d.heading);
        }
    }
    if let Ok(at) = g.player().and_then(|p| p.position()) {
        viper::log!("safehouses: you are at {:.2} {:.2} {:.2}", at.x, at.y, at.z);
    }
    g.notify("Coordinates written to viper.log")
}

// ---- proximity elevator & door warps ---------------------------------------------------------

fn detect_warp_zone(here: Vec3) -> Option<WarpZone> {
    let candidates = [
        (WarpZone::LobbyElevatorA, HOTEL_ELEVATOR_A, ELEVATOR_RADIUS),
        (WarpZone::LobbyElevatorB, HOTEL_ELEVATOR_B, ELEVATOR_RADIUS),
        (WarpZone::HallwayDoor, HOTEL_HALLWAY_DOOR, HALLWAY_DOOR_RADIUS),
        (WarpZone::SuiteExit, HOTEL_SUITE_701, SUITE_EXIT_RADIUS),
    ];
    candidates
        .into_iter()
        .map(|(zone, pos, radius)| (zone, here.distance(pos), radius))
        .filter(|&(_, dist, radius)| dist <= radius)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal))
        .map(|(zone, _, _)| zone)
}

fn try_proximity_warp(g: &Game, s: &Shared, trigger: &str) {
    if !prompts_on(g) || s.borrow().menu_open {
        return;
    }
    let Ok(me) = g.player() else { return };
    if me.vehicle().ok().flatten().is_some() {
        return;
    }
    let Ok(here) = me.position() else { return };
    let Some(z) = detect_warp_zone(here) else { return };
    let now = g.now_ms();
    {
        let mut st = s.borrow_mut();
        if now.saturating_sub(st.last_warp_ms) < WARP_COOLDOWN_MS {
            return;
        }
        st.last_warp_ms = now;
        st.active_zone = None;
    }
    execute_warp(g, &me, z, here, trigger);
}

fn execute_warp(g: &Game, me: &viper::Player<'_>, z: WarpZone, from: Vec3, trigger: &str) {
    let dst = z.destination();
    let _ = g.clear_help_text();
    match me.teleport(dst) {
        Ok(()) => {
            viper::log!(
                "safehouses: proximity warp triggered via {} at {} ({:.2}, {:.2}, {:.2}) -> ({:.2}, {:.2}, {:.2}): {}",
                trigger,
                z.label(),
                from.x,
                from.y,
                from.z,
                dst.x,
                dst.y,
                dst.z,
                z.arrived_msg()
            );
            let _ = g.notify(z.arrived_msg());
        }
        Err(e) => {
            viper::log!(
                "safehouses: proximity warp via {} at {} failed: {e:?}",
                trigger,
                z.label()
            );
        }
    }
}

fn proximity_tick(g: &Game, s: &Shared) {
    if !prompts_on(g) {
        let mut st = s.borrow_mut();
        if st.active_zone.take().is_some() {
            let _ = g.clear_help_text();
        }
        st.interact_was_down = false;
        return;
    }

    let Ok(me) = g.player() else { return };
    let on_foot = me.vehicle().ok().flatten().is_none();
    let menu_open = s.borrow().menu_open;
    let here = if on_foot && !menu_open { me.position().ok() } else { None };
    let zone = here.and_then(detect_warp_zone);

    let now = g.now_ms();
    let key_e_down = viper::host::focused_window().is_some() && viper::host::async_key_down(b'E' as i32);
    let context_down = controls::pressed(g, controls::CONTEXT) || controls::just_pressed(g, controls::CONTEXT);
    let interact_down = key_e_down || context_down;

    let mut do_warp: Option<(WarpZone, Vec3, &'static str)> = None;
    {
        let mut st = s.borrow_mut();
        let in_cooldown = now.saturating_sub(st.last_warp_ms) < WARP_COOLDOWN_MS;
        let prompt_zone = if in_cooldown { None } else { zone };
        if prompt_zone != st.active_zone {
            match prompt_zone {
                Some(z) => {
                    let _ = g.help_text_until_cleared(z.prompt());
                }
                None => {
                    let _ = g.clear_help_text();
                }
            }
            st.active_zone = prompt_zone;
        }
        if let (Some(z), Some(pos)) = (zone, here) {
            if interact_down && !st.interact_was_down && !in_cooldown {
                st.last_warp_ms = now;
                st.active_zone = None;
                let trigger = if key_e_down { "Key::E poll" } else { "INPUT_CONTEXT" };
                do_warp = Some((z, pos, trigger));
            }
        }
        st.interact_was_down = interact_down;
    }

    if let Some((z, pos, trigger)) = do_warp {
        execute_warp(g, &me, z, pos, trigger);
    }
}

// ---- blips and driveway cars -----------------------------------------------------------------------

fn blips_on(g: &Game) -> bool {
    g.store().get_bool("blips").unwrap_or(true)
}

fn clear_blips(g: &Game, s: &Shared) {
    for b in s.borrow_mut().blips.drain(..) {
        let _ = g.remove_blip(b);
    }
}

fn refresh_blips(g: &Game, s: &Shared) {
    clear_blips(g, s);
    if !blips_on(g) {
        return;
    }
    for h in houses(g).into_iter().filter(|h| owned(g, &h.id)) {
        match g.add_blip(BlipType::LOCATION, h.at) {
            Ok(b) => {
                let _ = g.set_blip_name(b, &h.name);
                s.borrow_mut().blips.push(b);
            }
            Err(e) => viper::log!("safehouses: no blip for {}: {e:?}", h.name),
        }
    }
}

fn driveway_tick(g: &Game, s: &Shared) {
    let Ok(me) = g.player() else { return };
    let Ok(here) = me.position() else { return };
    for h in houses(g).into_iter().filter(|h| owned(g, &h.id)) {
        let Some(d) = driveway(g, &h.id) else { continue };
        let dist = here.distance(d.at);
        let done = s.borrow().visited.iter().any(|(id, v)| id == &h.id && *v);
        if dist > LEAVE_RADIUS {
            s.borrow_mut().visited.retain(|(id, _)| id != &h.id);
            continue;
        }
        if done || dist > RESPAWN_RADIUS {
            continue;
        }
        // The car (or any car) already on the spot, or the player sitting in one there: nothing to do.
        let occupied = g
            .nearby_vehicles(RESPAWN_RADIUS + 10.0)
            .map(|vs| vs.iter().any(|v| v.position().is_ok_and(|p| p.distance(d.at) < 4.0)))
            .unwrap_or(false)
            || me.vehicle().ok().flatten().and_then(|v| v.position().ok()).is_some_and(|p| p.distance(d.at) < 4.0);
        if occupied {
            s.borrow_mut().visited.push((h.id.clone(), true));
            continue;
        }
        match g.spawn_vehicle(Model::from_hash(d.model), d.at, d.heading) {
            Ok(_) => {
                viper::log!("safehouses: driveway car back at {}", h.name);
                s.borrow_mut().visited.push((h.id.clone(), true));
            }
            // Model still streaming in: try again on the next tick.
            Err(Error::ModelStreaming) => {}
            Err(e) => {
                viper::log!("safehouses: driveway car for {} not spawned: {e:?}", h.name);
                s.borrow_mut().visited.push((h.id.clone(), true));
            }
        }
    }
}

// ---- menu --------------------------------------------------------------------------------------

struct SafeMenu {
    state: Shared,
}

impl SafeMenu {
    fn main_page(&self, g: &Game) -> Page {
        let here = g.player().and_then(|p| p.position()).ok();
        let mut list = houses(g);
        if let Some(h) = here {
            list.sort_by(|a, b| a.at.distance(h).partial_cmp(&b.at.distance(h)).unwrap_or(core::cmp::Ordering::Equal));
        }
        let near = here.and_then(|h| nearest_owned(g, h, SLEEP_NEAR_HOUSE));
        let near_detail = near.as_ref().map_or("not at a claimed house".to_string(), |h| h.name.clone());
        let mut rows = alloc::vec![
            Row::action("Sleep & save")
                .detail(near_detail.clone())
                .description("Within 30 m of a claimed house (or 3 m of its bed): +8 hours, healed, autosave"),
            Row::submenu("Wardrobe / Outfit")
                .detail(near.as_ref().map_or(String::new(), |h| h.name.clone()))
                .description("Save/wear outfit slots or edit your current clothes"),
            Row::action("Heal & Refill")
                .description("Restore full health and top up ammo for all carried weapons"),
            Row::action("Clear Interior NPCs")
                .description("Remove NPCs inside your current safehouse floor (within 25 m)"),
            Row::action("Take Elevator to Lobby")
                .detail("Ch.4 Hotel")
                .description("Warp down to Ch.4 Hotel Ground Floor Elevator B"),
            Row::action("Park this car here").description("Keeps the car you're in on this spot of the nearest claimed house"),
            Row::action("Record the bed here").description("Stand at the bed of a claimed house"),
            Row::action("Add this spot as a safehouse").description("For houses not in the list; claim it after"),
            Row::toggle("Map blips for claimed houses", blips_on(g)),
            Row::toggle("Hotel elevator & door prompts", prompts_on(g))
                .description("Show [E] proximity warp prompts at Ch.4 Hotel elevators & Suite 701 door"),
            Row::action("Log coordinates").description("Writes custom houses, beds and driveways to viper.log to share"),
        ];
        for h in &list {
            let dist = here.map_or(String::new(), |p| format!("{:.1} km", h.at.distance(p) / 1000.0));
            let tag = if owned(g, &h.id) { "claimed  " } else { "" };
            rows.push(Row::submenu(h.name.clone()).detail(format!("{tag}{dist}")));
        }
        self.state.borrow_mut().listed = list;
        Page::new(PAGE_MAIN, "Safehouses", rows)
    }

    fn house_page(&self, g: &Game, h: &House) -> Page {
        let car = driveway(g, &h.id);
        let mut rows = alloc::vec![
            Row::toggle("Claimed", owned(g, &h.id)).description("Free: a claimed house gets a blip, sleep & save and a driveway car"),
            Row::action("Go there"),
            Row::action("Set waypoint"),
            Row::action("Forget the driveway car").detail(if car.is_some() { "set" } else { "none" }),
            Row::action("Forget the bed").detail(if bed(g, &h.id).is_some() { "set" } else { "none" }),
        ];
        if h.custom {
            rows.push(Row::action("Remove this house"));
        }
        self.state.borrow_mut().open = Some(h.clone());
        Page::new(PAGE_HOUSE, h.name.clone(), rows)
    }

    fn wardrobe_page(&self, g: &Game) -> Page {
        let slot_detail = |slot: u8| {
            let n = outfit_slot_items(g, slot).len();
            if n == 0 {
                "empty".to_string()
            } else {
                format!("{n} items")
            }
        };
        let rows = alloc::vec![
            Row::submenu("Edit current clothes").description("View worn items, take pieces off, or put everything back"),
            Row::action("Save current outfit -> Slot 1").description("Persist what you wear now to Slot 1"),
            Row::action("Wear Outfit Slot 1").detail(slot_detail(1)),
            Row::action("Save current outfit -> Slot 2").description("Persist what you wear now to Slot 2"),
            Row::action("Wear Outfit Slot 2").detail(slot_detail(2)),
            Row::action("Save current outfit -> Slot 3").description("Persist what you wear now to Slot 3"),
            Row::action("Wear Outfit Slot 3").detail(slot_detail(3)),
        ];
        Page::new(PAGE_WARDROBE, "Wardrobe", rows)
    }

    fn clothes_page(&self, g: &Game) -> Result<Page> {
        let me = g.player()?;
        {
            let mut st = self.state.borrow_mut();
            if let Some(o) = st.wardrobe_before.take() {
                o.release(g);
            }
        }
        let now = Outfit::of(g, &me)?;
        let items = now.items(g);
        {
            let mut st = self.state.borrow_mut();
            st.wardrobe_items = items.clone();
            st.wardrobe_before = Some(now);
        }
        let mut rows: Vec<Row> = items
            .iter()
            .map(|i| {
                Row::action(format!("Item {:08X}", i.hash))
                    .detail(format!("style {:08X}", i.variant))
                    .description("Select to take this piece off")
            })
            .collect();
        rows.push(Row::action("Put everything back").description("Restore what you wore when this page opened"));
        Ok(Page::new(PAGE_CLOTHES, "Current Clothes", rows))
    }
}

impl MenuHandler for SafeMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        {
            let mut st = self.state.borrow_mut();
            st.menu_open = true;
            if st.active_zone.take().is_some() {
                let _ = g.clear_help_text();
            }
        }
        Ok(self.main_page(g))
    }

    fn closed(&mut self, g: &Game<'_>) {
        let mut st = self.state.borrow_mut();
        st.menu_open = false;
        if let Some(o) = st.wardrobe_before.take() {
            o.release(g);
        }
        st.wardrobe_items.clear();
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Toggled { page: PAGE_MAIN, row: ROW_BLIPS, on } => {
                g.store().set("blips", on)?;
                refresh_blips(g, &self.state);
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_PROMPTS, on } => {
                g.store().set("hotel_prompts", on)?;
                if !on && self.state.borrow_mut().active_zone.take().is_some() {
                    let _ = g.clear_help_text();
                }
            }
            Event::Selected { page: PAGE_MAIN, row } => match row {
                ROW_SLEEP => {
                    menu.close();
                    sleep(g)?;
                }
                ROW_WARDROBE => {
                    menu.push(self.wardrobe_page(g));
                }
                ROW_HEAL => {
                    heal_and_refill(g)?;
                }
                ROW_CLEAR_NPCS => {
                    clear_interior_npcs(g)?;
                }
                ROW_ELEVATOR => {
                    menu.close();
                    g.player()?.teleport(HOTEL_ELEVATOR_B)?;
                    self.state.borrow_mut().last_warp_ms = g.now_ms();
                    g.notify("Took elevator to Ch.4 Hotel - Lobby")?;
                }
                ROW_PARK => park_here(g)?,
                ROW_BED => record_bed(g)?,
                ROW_ADD => {
                    let at = g.player()?.position()?;
                    menu.close();
                    let state = self.state.clone();
                    return g.ask_text("Name this safehouse", "My safehouse", move |g, answer| {
                        let Some(name) = answer.map(|a| a.trim().to_string()).filter(|a| !a.is_empty()) else { return Ok(()) };
                        let id = add_custom(g, &name, at)?;
                        g.store().set(&format!("owned.{id}"), true)?;
                        refresh_blips(g, &state);
                        viper::log!("safehouses: added {name} at {:.2} {:.2} {:.2}", at.x, at.y, at.z);
                        g.notify(&format!("{name} added and claimed"))
                    });
                }
                ROW_LOG => log_coordinates(g)?,
                r if r >= ROW_HOUSES => {
                    let h = self.state.borrow().listed.get(r - ROW_HOUSES).cloned();
                    if let Some(h) = h {
                        menu.push(self.house_page(g, &h));
                    }
                }
                _ => {}
            },
            Event::Selected { page: PAGE_WARDROBE, row } => match row {
                W_CLOTHES => {
                    menu.push(self.clothes_page(g)?);
                }
                W_SAVE_1 | W_SAVE_2 | W_SAVE_3 => {
                    let slot = match row {
                        W_SAVE_1 => 1,
                        W_SAVE_2 => 2,
                        _ => 3,
                    };
                    save_outfit_slot(g, slot)?;
                    let p = self.wardrobe_page(g);
                    if let Some(page) = menu.page_mut() {
                        page.set_rows(p.rows);
                    }
                }
                W_WEAR_1 | W_WEAR_2 | W_WEAR_3 => {
                    let slot = match row {
                        W_WEAR_1 => 1,
                        W_WEAR_2 => 2,
                        _ => 3,
                    };
                    wear_outfit_slot(g, slot)?;
                }
                _ => {}
            },
            Event::Selected { page: PAGE_CLOTHES, row } => {
                let item = self.state.borrow().wardrobe_items.get(row).copied();
                if let Some(item) = item {
                    let me = g.player()?;
                    let edited = Outfit::of(g, &me)?;
                    if let Err(e) = edited.remove(g, item.hash) {
                        edited.release(g);
                        return Err(e);
                    }
                    let msg = format!("Took off item {:08X}", item.hash);
                    let res = edited.apply(g, &me, move |g, r| {
                        edited.release(g);
                        match r {
                            Ok(()) => g.notify(&msg),
                            Err(e) => g.notify(&format!("Couldn't update clothes: {e}")),
                        }
                    });
                    if res.is_err() {
                        edited.release(g);
                    }
                    res?;
                } else if let Some(before) = self.state.borrow().wardrobe_before {
                    let me = g.player()?;
                    before.apply(g, &me, move |g, r| match r {
                        Ok(()) => g.notify("Put everything back"),
                        Err(e) => g.notify(&format!("Couldn't restore clothes: {e}")),
                    })?;
                }
            }
            Event::Toggled { page: PAGE_HOUSE, row: H_CLAIM, on } => {
                let Some(h) = self.state.borrow().open.clone() else { return Ok(()) };
                g.store().set(&format!("owned.{}", h.id), on)?;
                refresh_blips(g, &self.state);
                g.notify(&if on { format!("{} is yours", h.name) } else { format!("{} released", h.name) })?;
            }
            Event::Selected { page: PAGE_HOUSE, row } => {
                let Some(h) = self.state.borrow().open.clone() else { return Ok(()) };
                match row {
                    H_GO => {
                        menu.close();
                        g.player()?.teleport(h.at)?;
                        self.state.borrow_mut().last_warp_ms = g.now_ms();
                    }
                    H_WAYPOINT => {
                        g.set_waypoint(h.at)?;
                        g.notify(&format!("Waypoint set: {}", h.name))?;
                    }
                    H_CLEAR_CAR => {
                        g.store().remove(&format!("drive.{}", h.id));
                        let p = self.house_page(g, &h);
                        if let Some(page) = menu.page_mut() {
                            page.set_rows(p.rows);
                        }
                    }
                    H_CLEAR_BED => {
                        g.store().remove(&format!("bed.{}", h.id));
                        let p = self.house_page(g, &h);
                        if let Some(page) = menu.page_mut() {
                            page.set_rows(p.rows);
                        }
                    }
                    H_REMOVE if h.custom => {
                        for k in ["house", "owned", "bed", "drive"] {
                            g.store().remove(&format!("{k}.{}", h.id));
                        }
                        refresh_blips(g, &self.state);
                        menu.close();
                        g.notify(&format!("{} removed", h.name))?;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(())
    }
}
