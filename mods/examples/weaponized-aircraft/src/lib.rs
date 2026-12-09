//! Weaponized Aircrafts (`weaponized-aircraft` v0.1.0) for GTA VI (VIper).
//!
//! Default key (rebindable in VIper's Key Bindings tab):
//! - **F9**: Open the Weaponized Aircrafts menu
//!
//! Features:
//! - Scans GTA VI's live vehicle catalog for every Buzzard, Valkyrie, Sea Sparrow,
//!   Lazer, Cargobob, and other military/aircraft variant (including unnamed/hashed
//!   mission variants).
//! - Exposes GTA VI's native vehicle customisation item installer
//!   (`ADD_VEHICLE_CUSTOM_ITEM` / `REMOVE_VEHICLE_CUSTOM_ITEM`) on your current or
//!   nearest aircraft so you can equip weapon/missile/minigun/turret items by slot
//!   or equip all allowed items at once.
//! - Includes a diagnostic dumper (`viper.log`) to capture exact model & item hashes
//!   for 1-click presets.

#![no_std]
extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::catalog::VehicleModel;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Error, Flow, Game, Key, Mod, Model, Result, Vehicle, VehicleCustomItem};

viper::register!(register);

const PAGE_MAIN: u32 = 0;
const PAGE_PRIORITY: u32 = 1;
const PAGE_CUSTOM: u32 = 2;
const PAGE_SLOT: u32 = 3;
const PAGE_OTHER: u32 = 4;
const PAGE_UNNAMED: u32 = 5;

const ROW_PRIORITY: usize = 0;
const ROW_CUSTOM: usize = 1;
const ROW_OTHER: usize = 2;
const ROW_UNNAMED: usize = 3;
const ROW_AUTO_EQUIP: usize = 4;
const ROW_DUMP_LOG: usize = 5;

const AIRCRAFT_KEYWORDS: &[&str] = &[
    "sparrow",
    "buzzard",
    "valkyrie",
    "lazer",
    "savage",
    "hunter",
    "akula",
    "annihilator",
    "hydra",
    "cargobob",
    "conada",
    "raiju",
    "avenger",
    "frogger",
    "maverick",
    "swift",
    "volatus",
    "supervolito",
    "havok",
    "skylift",
    "polmav",
    "strikeforce",
    "titan",
    "bombushka",
    "molotok",
    "nokota",
    "pyro",
    "rogue",
    "seabreeze",
    "starling",
    "tula",
    "alkonost",
    "duster",
    "cuban",
    "mammatus",
    "velum",
    "vestra",
    "shamal",
    "luxor",
    "nimbus",
    "miljet",
    "besra",
    "howard",
    "mogul",
    "microlight",
    "blimp",
    "heli",
    "chopper",
    "jet",
    "plane",
    "gunship",
    "armed",
    "military",
];

const KNOWN_MILITARY_NAMES: &[&str] = &[
    "seasparrow",
    "seasparrow2",
    "seasparrow3",
    "sparrow",
    "buzzard",
    "buzzard2",
    "valkyrie",
    "valkyrie2",
    "lazer",
    "hydra",
    "savage",
    "hunter",
    "akula",
    "annihilator",
    "annihilator2",
    "cargobob",
    "cargobob2",
    "cargobob3",
    "cargobob4",
    "conada",
    "conada2",
    "polmav",
    "maverick",
    "frogger",
    "frogger2",
    "raiju",
    "avenger",
    "strikeforce",
    "tula",
    "rogue",
    "seabreeze",
    "molotok",
    "pyro",
    "starling",
    "nokota",
    "bombushka",
    "alkonost",
    "titan",
    "besra",
];

fn joaat(s: &str) -> u32 {
    let mut h: u32 = 0;
    for b in s.bytes() {
        let c = b.to_ascii_lowercase() as u32;
        h = h.wrapping_add(c);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    h
}

fn is_aircraft_match(vm: &VehicleModel) -> bool {
    let label = vm.label().to_ascii_lowercase();
    for &kw in AIRCRAFT_KEYWORDS {
        if label.contains(kw) {
            return true;
        }
    }
    let h32 = vm.model.hash() as u32;
    for &name in KNOWN_MILITARY_NAMES {
        if joaat(name) == h32 {
            return true;
        }
    }
    false
}

fn is_priority_aircraft(vm: &VehicleModel) -> bool {
    let label = vm.label().to_ascii_lowercase();
    let h32 = vm.model.hash() as u32;
    label.contains("sparrow")
        || label.contains("buzzard")
        || label.contains("valkyrie")
        || label.contains("lazer")
        || label.contains("savage")
        || label.contains("hunter")
        || label.contains("akula")
        || label.contains("annihilator")
        || label.contains("hydra")
        || label.contains("cargobob")
        || joaat("seasparrow") == h32
        || joaat("seasparrow2") == h32
        || joaat("seasparrow3") == h32
        || joaat("buzzard") == h32
        || joaat("buzzard2") == h32
        || joaat("valkyrie") == h32
        || joaat("valkyrie2") == h32
}

/// Runs `f` on the player's current vehicle, or the nearest vehicle within 35 m.
fn with_target_vehicle<R>(g: &Game<'_>, f: impl FnOnce(&Vehicle<'_>) -> R) -> Option<R> {
    let me = g.player().ok()?;
    if let Ok(Some(v)) = me.vehicle() {
        return Some(f(&v));
    }
    let pos = me.position().ok()?;
    let mut best: Option<(f32, Vehicle<'_>)> = None;
    for v in g.vehicles() {
        if let Ok(vp) = v.position() {
            let dx = vp.x - pos.x;
            let dy = vp.y - pos.y;
            let dz = vp.z - pos.z;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= 35.0 * 35.0 && best.as_ref().map_or(true, |(bd, _)| d2 < *bd) {
                best = Some((d2, v));
            }
        }
    }
    best.map(|(_, v)| f(&v))
}

fn vehicle_label_for(g: &Game<'_>, model: Model) -> String {
    let h = model.hash();
    for vm in g.vehicle_models() {
        if vm.model.hash() == h {
            return format!("{} ({:#010x})", vm.label(), h as u32);
        }
    }
    format!("{:#010x}", h as u32)
}

struct State {
    auto_equip_all: bool,
    pending_auto_equip: u32,
    last_spawn_label: String,
    priority_list: Vec<VehicleModel>,
    other_list: Vec<VehicleModel>,
    unnamed_list: Vec<VehicleModel>,
    slot_list: Vec<u32>,
    open_slot: u32,
    open_slot_items: Vec<VehicleCustomItem>,
}

impl State {
    fn new() -> Self {
        Self {
            auto_equip_all: false,
            pending_auto_equip: 0,
            last_spawn_label: String::new(),
            priority_list: Vec::new(),
            other_list: Vec::new(),
            unnamed_list: Vec::new(),
            slot_list: Vec::new(),
            open_slot: 0,
            open_slot_items: Vec::new(),
        }
    }

    fn refresh_catalogs(&mut self, g: &Game<'_>) {
        let all = g.vehicle_models();
        self.priority_list.clear();
        self.other_list.clear();
        self.unnamed_list.clear();
        for vm in all {
            if is_priority_aircraft(&vm) {
                self.priority_list.push(vm);
            } else if is_aircraft_match(&vm) {
                self.other_list.push(vm);
            } else if vm.name.is_empty() {
                self.unnamed_list.push(vm);
            }
        }
    }

    fn spawn_aircraft(&mut self, g: &Game<'_>, vm: &VehicleModel) {
        let label = vm.label();
        match g.spawn_vehicle_cheat(vm.model) {
            Ok(()) => {
                self.last_spawn_label = label.clone();
                viper::log!(
                    "weaponized-aircraft: spawned '{}' (hash={:#018x})",
                    label,
                    vm.model.hash()
                );
                if self.auto_equip_all {
                    self.pending_auto_equip = 6; // ~1.2s at 200ms timer
                    let _ = g.notify(&format!("Spawned {label} (auto-equipping...)"));
                } else {
                    let _ = g.notify(&format!("Spawned {label}"));
                }
            }
            Err(e) => {
                viper::log!("weaponized-aircraft: spawn '{}' failed: {e}", label);
                let _ = g.notify(&format!("Spawn failed: {e}"));
            }
        }
    }

    fn equip_all_on_target(&self, g: &Game<'_>) -> Result<(usize, usize)> {
        with_target_vehicle(g, |v| {
            let items = v.custom_items()?;
            let total = items.len();
            let mut added = 0usize;
            for item in &items {
                if !item.installed && v.add_custom_item(item.hash).is_ok() {
                    added += 1;
                }
            }
            let vname = v
                .model()
                .map(|m| vehicle_label_for(g, m))
                .unwrap_or_else(|_| String::from("vehicle"));
            viper::log!(
                "weaponized-aircraft: equip_all on {} -> added {added}/{total} custom items",
                vname
            );
            Ok((added, total))
        })
        .unwrap_or(Err(Error::NotFound))
    }

    fn remove_all_on_target(&self, g: &Game<'_>) -> Result<(usize, usize)> {
        with_target_vehicle(g, |v| {
            let items = v.custom_items()?;
            let total = items.len();
            let mut removed = 0usize;
            for item in &items {
                if item.installed && v.remove_custom_item(item.hash).is_ok() {
                    removed += 1;
                }
            }
            Ok((removed, total))
        })
        .unwrap_or(Err(Error::NotFound))
    }

    fn dump_diagnostics(&self, g: &Game<'_>) {
        let all = g.vehicle_models();
        let mut aircraft_count = 0usize;
        let mut unnamed_count = 0usize;
        viper::log!(
            "weaponized-aircraft: === AIRCRAFT CATALOG DUMP ({} total vehicles) ===",
            all.len()
        );
        for vm in &all {
            if is_aircraft_match(vm) {
                aircraft_count += 1;
                viper::log!(
                    "  [AIRCRAFT] label='{}' make='{}' name='{}' hash={:#018x} (u32={:#010x})",
                    vm.label(),
                    vm.make,
                    vm.name,
                    vm.model.hash(),
                    vm.model.hash() as u32
                );
            } else if vm.name.is_empty() {
                unnamed_count += 1;
                viper::log!(
                    "  [UNNAMED]  label='{}' hash={:#018x} (u32={:#010x})",
                    vm.label(),
                    vm.model.hash(),
                    vm.model.hash() as u32
                );
            }
        }
        viper::log!(
            "weaponized-aircraft: matched {aircraft_count} aircraft, {unnamed_count} unnamed models"
        );

        let logged_veh = with_target_vehicle(g, |v| {
            let vname = v
                .model()
                .map(|m| vehicle_label_for(g, m))
                .unwrap_or_else(|_| String::from("unknown"));
            viper::log!("weaponized-aircraft: === TARGET VEHICLE: {} ===", vname);
            match v.custom_items() {
                Ok(items) => {
                    viper::log!("  custom_items count = {}", items.len());
                    for it in &items {
                        viper::log!(
                            "    slot={} hash={:#010x} installed={}",
                            it.slot,
                            it.hash,
                            it.installed
                        );
                    }
                }
                Err(e) => viper::log!("  custom_items error: {e}"),
            }
            match v.parts() {
                Ok(parts) => {
                    viper::log!("  parts count = {}", parts.len());
                    for p in &parts {
                        viper::log!("    part hash={:#010x} on={}", p.hash, p.on);
                    }
                }
                Err(e) => viper::log!("  parts error: {e}"),
            }
        });
        if logged_veh.is_none() {
            viper::log!("weaponized-aircraft: no current or nearby vehicle within 35m");
        }
        let _ = g.notify(&format!(
            "Dumped {aircraft_count} aircraft + {unnamed_count} unnamed + vehicle items to viper.log"
        ));
    }
}

struct AircraftMenu {
    state: Rc<RefCell<State>>,
}

impl AircraftMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let mut s = self.state.borrow_mut();
        s.refresh_catalogs(g);
        let p_cnt = s.priority_list.len();
        let o_cnt = s.other_list.len();
        let u_cnt = s.unnamed_list.len();
        let auto = s.auto_equip_all;

        let target_hint = with_target_vehicle(g, |v| {
            let cnt = v.custom_items().map(|c| c.len()).unwrap_or(0);
            format!("{cnt} items")
        })
        .unwrap_or_else(|| String::from("none"));

        Page::new(
            PAGE_MAIN,
            "Weaponized Aircrafts",
            alloc::vec![
                Row::submenu(format!("Priority Military Aircraft ({p_cnt})")),
                Row::submenu(format!("Current Aircraft Weapons & Mods ({target_hint})")),
                Row::submenu(format!("All Other Aircraft ({o_cnt})")),
                Row::submenu(format!("Unnamed / Mission Variants ({u_cnt})")),
                Row::toggle("Auto-Equip All Custom Items on Spawn", auto),
                Row::action("Dump Aircraft Catalog & Target Items to viper.log"),
            ],
        )
    }

    fn build_vehicle_page(&self, page_id: u32, title: &str, list: &[VehicleModel]) -> Page {
        let rows: Vec<Row> = if list.is_empty() {
            alloc::vec![Row::action("No matching models found in catalog")]
        } else {
            list.iter()
                .map(|vm| {
                    let h32 = vm.model.hash() as u32;
                    Row::action(format!("{}  [{:#010x}]", vm.label(), h32))
                })
                .collect()
        };
        Page::new(page_id, title, rows)
    }

    fn build_custom_page(&self, g: &Game<'_>) -> Page {
        let mut s = self.state.borrow_mut();
        s.slot_list.clear();

        let info = with_target_vehicle(g, |v| {
            let vname = v
                .model()
                .map(|m| vehicle_label_for(g, m))
                .unwrap_or_else(|_| String::from("Aircraft"));
            let items = v.custom_items().unwrap_or_default();
            (vname, items)
        });

        let Some((vname, items)) = info else {
            return Page::new(
                PAGE_CUSTOM,
                "Aircraft Weapons & Mods",
                alloc::vec![Row::action(
                    "Get in or stand within 35m of an aircraft first"
                )],
            );
        };

        let installed = items.iter().filter(|i| i.installed).count();

        let mut slots: Vec<u32> = Vec::new();
        for it in &items {
            if !slots.contains(&it.slot) {
                slots.push(it.slot);
            }
        }
        slots.sort_unstable();
        s.slot_list = slots.clone();

        let mut rows = Vec::new();
        rows.push(Row::action(format!(
            "Equip ALL Allowed Items ({installed}/{} installed)",
            items.len()
        )));
        rows.push(Row::action("Remove ALL Custom Items"));
        for &slot in &slots {
            let total_s = items.iter().filter(|i| i.slot == slot).count();
            let inst_s = items.iter().filter(|i| i.slot == slot && i.installed).count();
            rows.push(Row::submenu(format!(
                "Slot {slot}  ({inst_s}/{total_s} installed)"
            )));
        }

        Page::new(PAGE_CUSTOM, format!("Mods: {vname}"), rows)
    }

    fn build_slot_page(&self, g: &Game<'_>, slot: u32) -> Page {
        let mut s = self.state.borrow_mut();
        s.open_slot = slot;
        s.open_slot_items.clear();

        let items_opt = with_target_vehicle(g, |v| {
            v.custom_items()
                .unwrap_or_default()
                .into_iter()
                .filter(|i| i.slot == slot)
                .collect::<Vec<VehicleCustomItem>>()
        });

        let Some(items) = items_opt else {
            return Page::new(
                PAGE_SLOT,
                format!("Slot {slot}"),
                alloc::vec![Row::action("No target aircraft nearby")],
            );
        };
        let rows: Vec<Row> = items
            .iter()
            .map(|it| Row::toggle(format!("Item {:#010x}", it.hash), it.installed))
            .collect();
        s.open_slot_items = items;
        Page::new(PAGE_SLOT, format!("Slot {slot} Items"), rows)
    }
}

impl MenuHandler for AircraftMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_PRIORITY,
            } => {
                let list = self.state.borrow().priority_list.clone();
                menu.push(self.build_vehicle_page(
                    PAGE_PRIORITY,
                    "Priority Military Aircraft",
                    &list,
                ));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_CUSTOM,
            } => {
                menu.push(self.build_custom_page(g));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_OTHER,
            } => {
                let list = self.state.borrow().other_list.clone();
                menu.push(self.build_vehicle_page(PAGE_OTHER, "All Other Aircraft", &list));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_UNNAMED,
            } => {
                let list = self.state.borrow().unnamed_list.clone();
                menu.push(self.build_vehicle_page(
                    PAGE_UNNAMED,
                    "Unnamed / Mission Variants",
                    &list,
                ));
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_AUTO_EQUIP,
                on,
            } => {
                self.state.borrow_mut().auto_equip_all = on;
                let _ = g.store().set("weaponized_aircraft.auto_equip", on);
                let _ = g.notify(if on {
                    "Auto-Equip Custom Items on Spawn: ON"
                } else {
                    "Auto-Equip Custom Items on Spawn: OFF"
                });
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_DUMP_LOG,
            } => {
                self.state.borrow().dump_diagnostics(g);
            }
            Event::Selected {
                page: PAGE_PRIORITY,
                row,
            } => {
                let vm = self.state.borrow().priority_list.get(row).cloned();
                if let Some(vm) = vm {
                    self.state.borrow_mut().spawn_aircraft(g, &vm);
                }
            }
            Event::Selected {
                page: PAGE_OTHER,
                row,
            } => {
                let vm = self.state.borrow().other_list.get(row).cloned();
                if let Some(vm) = vm {
                    self.state.borrow_mut().spawn_aircraft(g, &vm);
                }
            }
            Event::Selected {
                page: PAGE_UNNAMED,
                row,
            } => {
                let vm = self.state.borrow().unnamed_list.get(row).cloned();
                if let Some(vm) = vm {
                    self.state.borrow_mut().spawn_aircraft(g, &vm);
                }
            }
            Event::Selected {
                page: PAGE_CUSTOM,
                row: 0,
            } => {
                match self.state.borrow().equip_all_on_target(g) {
                    Ok((added, total)) => {
                        let _ = g.notify(&format!("Equipped {added} new items ({total} total)"));
                    }
                    Err(e) => {
                        let _ = g.notify(&format!("Equip failed: {e}"));
                    }
                }
                let refreshed = self.build_custom_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(refreshed.rows);
                }
            }
            Event::Selected {
                page: PAGE_CUSTOM,
                row: 1,
            } => {
                match self.state.borrow().remove_all_on_target(g) {
                    Ok((removed, _)) => {
                        let _ = g.notify(&format!("Removed {removed} custom items"));
                    }
                    Err(e) => {
                        let _ = g.notify(&format!("Remove failed: {e}"));
                    }
                }
                let refreshed = self.build_custom_page(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(refreshed.rows);
                }
            }
            Event::Selected {
                page: PAGE_CUSTOM,
                row,
            } if row >= 2 => {
                let slot_opt = self.state.borrow().slot_list.get(row - 2).copied();
                if let Some(slot) = slot_opt {
                    menu.push(self.build_slot_page(g, slot));
                }
            }
            Event::Toggled {
                page: PAGE_SLOT,
                row,
                on,
            } => {
                let item_opt = self.state.borrow().open_slot_items.get(row).copied();
                if let Some(it) = item_opt {
                    with_target_vehicle(g, |v| {
                        let res = if on {
                            v.add_custom_item(it.hash)
                        } else {
                            v.remove_custom_item(it.hash)
                        };
                        match res {
                            Ok(()) => {
                                let verb = if on { "Installed" } else { "Removed" };
                                viper::log!(
                                    "weaponized-aircraft: {verb} slot={} item={:#010x}",
                                    it.slot,
                                    it.hash
                                );
                                let _ = g.notify(&format!("{verb} item {:#010x}", it.hash));
                            }
                            Err(e) => {
                                let _ = g.notify(&format!("Item {:#010x} failed: {e}", it.hash));
                            }
                        }
                    });
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(State::new()));

    let s_start = Rc::clone(&state);
    m.on_start(move |g| {
        let auto = g
            .store()
            .get_bool("weaponized_aircraft.auto_equip")
            .unwrap_or(false);
        s_start.borrow_mut().auto_equip_all = auto;
        let s_timer = Rc::clone(&s_start);
        g.every(200, move |g| {
            let mut s = s_timer.borrow_mut();
            if s.pending_auto_equip > 0 {
                s.pending_auto_equip -= 1;
                if s.pending_auto_equip == 0 {
                    if let Ok((added, total)) = s.equip_all_on_target(g) {
                        let _ = g.notify(&format!(
                            "Auto-equipped {added}/{total} custom items on {}",
                            s.last_spawn_label
                        ));
                    }
                }
            }
            Ok(Flow::Continue)
        });
        Ok(())
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F9, AircraftMenu { state: s_menu });
}
