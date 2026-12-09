//! Vehicle Tracker Remover (`vehicle-tracker-remover` v0.2.0) for GTA VI (VIper).
//!
//! Strips anti-theft trackers, immobilizers, alarms, door locks, stolen flags, and
//! police wanted-level triggers from your current or nearest vehicle in one click,
//! registers any vehicle as the active protagonist's owned/personal vehicle,
//! or strips automatically whenever you enter a vehicle.
//!
//! Default keys (all rebindable in VIper's Key Bindings tab or
//! `mods/viper_vehicle_tracker_remover.toml`):
//! - **F10**: Open the Vehicle Tracker Remover menu
//! - `strip_tracker` (unbound by default): 1-click Strip Tracker & Immobilizer
//! - `register_personal_vehicle` (unbound by default): 1-click Register as Personal Vehicle
//! - `toggle_auto_strip` (unbound by default): Toggle Auto-Strip on Enter

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::commands::Args;
use viper::events::GameEvent;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Blip, Game, Key, Mod, Model, Result, ScriptHandle, Vehicle};

viper::register!(register);

// ---------------------------------------------------------------------------
// Verified GTA VI native hashes (verified in game_scarlett_master.exe / natives.json)
// ---------------------------------------------------------------------------
const HASH_SET_VEHICLE_IS_STOLEN: u64 = 0x200DA36593CD037E; // (Vehicle, BOOL) -> void
const HASH_IS_VEHICLE_STOLEN: u64 = 0x14E9193CDDCCA2CF; // (Vehicle) -> BOOL
const HASH_SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER: u64 = 0x12C6863A44A5C057; // (Vehicle, BOOL) -> void
const HASH_SET_VEHICLE_INFLUENCES_WANTED_LEVEL: u64 = 0x02AFE25D3E7BD0BF; // (Vehicle, BOOL) -> void
const HASH_SET_VEHICLE_ALARM: u64 = 0xAF1B44ADE11A2AB3; // (Vehicle, BOOL) -> void
const HASH_IS_VEHICLE_ALARM_ACTIVATED: u64 = 0xBADBA0A62170658B; // (Vehicle) -> BOOL
const HASH_SET_VEHICLE_UNDRIVEABLE: u64 = 0x8EC5D56B9177B454; // (Vehicle, BOOL) -> void
const HASH_STOP_BRINGING_VEHICLE_TO_HALT: u64 = 0x0225E7D183F9CCF4; // (Vehicle) -> void
const HASH_SET_VEHICLE_DOORS_LOCKED: u64 = 0xF8A2AA2669087595; // (Vehicle, int) -> void
const HASH_SET_VEHICLE_DOORS_LOCKED_FOR_ALL_PLAYERS: u64 = 0x56B70723DC7E6882; // (Vehicle, BOOL) -> void
const HASH_SET_DONT_ALLOW_PLAYER_ENTER_IF_LOCKED: u64 = 0x36FC48F69C23E0DD; // (Vehicle, BOOL) -> void
const HASH_GET_VEHICLE_DOOR_LOCK_STATUS: u64 = 0xB0DB962C379802EB; // (Vehicle) -> int
const HASH_SET_VEHICLE_ENGINE_ON: u64 = 0x3465D18749B305EB; // (Vehicle, BOOL, BOOL, BOOL) -> void
const HASH_GET_VEHICLE_ENGINE_HEALTH: u64 = 0xBC4DDF7E6F240053; // (Vehicle) -> float
const HASH_SET_VEHICLE_ENGINE_HEALTH: u64 = 0x74B9AB107423A466; // (Vehicle, float) -> void
const HASH_IS_VEHICLE_DRIVEABLE: u64 = 0xF09D8C864792D64E; // (Vehicle, BOOL, BOOL) -> BOOL
const HASH_GET_BLIP_FROM_ENTITY: u64 = 0x4292902F92D3BE57; // (Entity, Hash) -> Blip
const HASH_CLEAR_BLIP: u64 = 0xD1E674FEFE46D735; // (Blip) -> BOOL
// Verified ownership / personal-vehicle registration natives (natives.json, build 1.0.2.1):
const HASH_SET_VEHICLE_IS_CONSIDERED_BY_PLAYER: u64 = 0x93A7DA1AAB7FF2C7; // (Vehicle, BOOL) -> void
const HASH_SET_VEHICLE_CAN_SAVE_IN_GARAGE: u64 = 0x644FAD83099BCA80; // (Vehicle, BOOL) -> void
const HASH_SET_VEHICLE_NEEDS_TO_BE_HOTWIRED: u64 = 0xE0EF4FFB6A7C23C7; // (Vehicle, BOOL) -> void
const HASH_SET_VEHICLE_NOT_STEALABLE_AMBIENTLY: u64 = 0xA654094DF6368F51; // (Vehicle, BOOL) -> void
const HASH_GET_PLAYER_INDEX: u64 = 0x26A8372BB81C7A4F; // () -> int
const HASH_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB683FC651CCE47; // (int) -> int

const CHAR_HASH_JASON: u32 = 0x257E_5BAC;
const CHAR_HASH_LUCIA: u32 = 0x2FE5_AF54;

const NEAREST_VEHICLE_RADIUS_M: f32 = 25.0;
const VEHICLELOCK_UNLOCKED: i32 = 1;

const PAGE_MAIN: u32 = 0;

const ROW_STRIP_NOW: usize = 0;
const ROW_REGISTER_PV: usize = 1;
const ROW_AUTO_STRIP: usize = 2;
const ROW_CLEAR_WANTED: usize = 3;
const ROW_STRIP_NEARBY: usize = 4;
const ROW_STATUS: usize = 5;

struct State {
    auto_strip_on_enter: bool,
    clear_wanted_on_strip: bool,
    stripped_count: u32,
    registered_handle: Option<ScriptHandle>,
    registered_name: Option<String>,
    registered_owner: Option<String>,
    registered_blip: Option<Blip>,
}

impl State {
    fn new() -> Self {
        Self {
            auto_strip_on_enter: true,
            clear_wanted_on_strip: false,
            stripped_count: 0,
            registered_handle: None,
            registered_name: None,
            registered_owner: None,
            registered_blip: None,
        }
    }

    fn load(&mut self, g: &Game<'_>) {
        let s = g.store();
        self.auto_strip_on_enter = s.get_bool("tracker_remover.auto_strip").unwrap_or(true);
        self.clear_wanted_on_strip = s.get_bool("tracker_remover.clear_wanted").unwrap_or(false);
    }

    fn save(&self, g: &Game<'_>) {
        let s = g.store();
        let _ = s.set("tracker_remover.auto_strip", self.auto_strip_on_enter);
        let _ = s.set("tracker_remover.clear_wanted", self.clear_wanted_on_strip);
    }
}

struct SecurityStatus {
    stolen: bool,
    alarm_active: bool,
    lock_status: i32,
    driveable: bool,
    engine_on: bool,
}

// ---------------------------------------------------------------------------
// Native vehicle security & tracker helpers
// ---------------------------------------------------------------------------

fn read_security_status(g: &Game<'_>, veh: &Vehicle<'_>) -> Option<SecurityStatus> {
    let h = veh.handle().ok()?;

    let mut a = Args::new();
    a.handle(h);
    // SAFETY: VEHICLE::IS_VEHICLE_STOLEN(Vehicle) -> BOOL
    let stolen = unsafe { g.call_by_hash(HASH_IS_VEHICLE_STOLEN, &a, 1) }
        .map(|r| r.bool())
        .unwrap_or(false);

    let mut b = Args::new();
    b.handle(h);
    // SAFETY: VEHICLE::IS_VEHICLE_ALARM_ACTIVATED(Vehicle) -> BOOL
    let alarm_active = unsafe { g.call_by_hash(HASH_IS_VEHICLE_ALARM_ACTIVATED, &b, 1) }
        .map(|r| r.bool())
        .unwrap_or(false);

    let mut c = Args::new();
    c.handle(h);
    // SAFETY: VEHICLE::GET_VEHICLE_DOOR_LOCK_STATUS(Vehicle) -> int
    let lock_status = unsafe { g.call_by_hash(HASH_GET_VEHICLE_DOOR_LOCK_STATUS, &c, 1) }
        .map(|r| r.i32())
        .unwrap_or(0);

    let mut d = Args::new();
    d.handle(h).bool(false).bool(false);
    // SAFETY: VEHICLE::IS_VEHICLE_DRIVEABLE(Vehicle, BOOL, BOOL) -> BOOL
    let driveable = unsafe { g.call_by_hash(HASH_IS_VEHICLE_DRIVEABLE, &d, 1) }
        .map(|r| r.bool())
        .unwrap_or(true);

    let engine_on = veh.is_engine_on().unwrap_or(false);

    Some(SecurityStatus {
        stolen,
        alarm_active,
        lock_status,
        driveable,
        engine_on,
    })
}

/// Strips anti-theft tracker flags, alarm, immobilizer, door locks, and stolen status
/// from `veh`, marks it player-owned, and starts the engine.
fn strip_vehicle_security(g: &Game<'_>, veh: &Vehicle<'_>, start_engine: bool) -> Result<()> {
    let h: ScriptHandle = veh.handle()?;

    // 1. Clear stolen flag & mark as player-owned
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_IS_STOLEN(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_IS_STOLEN, &a, 0) };
    }
    {
        let mut a = Args::new();
        a.handle(h).bool(true);
        // SAFETY: VEHICLE::SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER, &a, 0) };
    }

    // 2. Disable police wanted-level / tracker dispatch influence
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_INFLUENCES_WANTED_LEVEL(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_INFLUENCES_WANTED_LEVEL, &a, 0) };
    }

    // 3. Kill anti-theft alarm
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_ALARM(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_ALARM, &a, 0) };
    }

    // 4. Disable immobilizer & cancel any active remote-halt
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_UNDRIVEABLE(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_UNDRIVEABLE, &a, 0) };
    }
    {
        let mut a = Args::new();
        a.handle(h);
        // SAFETY: VEHICLE::STOP_BRINGING_VEHICLE_TO_HALT(Vehicle) -> void
        let _ = unsafe { g.call_by_hash(HASH_STOP_BRINGING_VEHICLE_TO_HALT, &a, 0) };
    }

    // 5. Unlock all doors & clear player-entry lock restrictions
    {
        let mut a = Args::new();
        a.handle(h).i32(VEHICLELOCK_UNLOCKED);
        // SAFETY: VEHICLE::SET_VEHICLE_DOORS_LOCKED(Vehicle, int) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_DOORS_LOCKED, &a, 0) };
    }
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_DOORS_LOCKED_FOR_ALL_PLAYERS(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_DOORS_LOCKED_FOR_ALL_PLAYERS, &a, 0) };
    }
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::SET_DONT_ALLOW_PLAYER_TO_ENTER_VEHICLE_IF_LOCKED_FOR_PLAYER(Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_DONT_ALLOW_PLAYER_ENTER_IF_LOCKED, &a, 0) };
    }

    // 6. Restore engine health if immobilizer stalled/damaged it, and hot-start engine
    {
        let mut a = Args::new();
        a.handle(h);
        // SAFETY: VEHICLE::GET_VEHICLE_ENGINE_HEALTH(Vehicle) -> float
        if let Some(res) = unsafe { g.call_by_hash(HASH_GET_VEHICLE_ENGINE_HEALTH, &a, 1) } {
            let hp = res.f32();
            if hp.is_finite() && hp < 900.0 {
                let mut b = Args::new();
                b.handle(h).f32(1000.0);
                // SAFETY: VEHICLE::SET_VEHICLE_ENGINE_HEALTH(Vehicle, float) -> void
                let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_ENGINE_HEALTH, &b, 0) };
            }
        }
    }
    if start_engine {
        let mut a = Args::new();
        a.handle(h).bool(true).bool(true).bool(false);
        // SAFETY: VEHICLE::SET_VEHICLE_ENGINE_ON(Vehicle, BOOL, BOOL, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_ENGINE_ON, &a, 0) };
    }

    // 7. Clear any attached tracker blip on the vehicle (if one exists)
    {
        let mut a = Args::new();
        a.handle(h).u32(0);
        // SAFETY: HUD::GET_BLIP_FROM_ENTITY(Entity, Hash) -> Blip
        if let Some(res) = unsafe { g.call_by_hash(HASH_GET_BLIP_FROM_ENTITY, &a, 1) } {
            let blip = res.u32();
            if blip != 0 {
                let mut b = Args::new();
                b.u32(blip);
                // SAFETY: MAP::_CLEAR_BLIP(Blip) -> BOOL
                let _ = unsafe { g.call_by_hash(HASH_CLEAR_BLIP, &b, 1) };
            }
        }
    }

    // 8. Clear hotwire requirement so the vehicle starts cleanly without breaking ignition
    {
        let mut a = Args::new();
        a.handle(h).bool(false);
        // SAFETY: VEHICLE::_0xE0EF4FFB6A7C23C7 (SET_VEHICLE_NEEDS_TO_BE_HOTWIRED) (Vehicle, BOOL) -> void
        let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_NEEDS_TO_BE_HOTWIRED, &a, 0) };
    }

    Ok(())
}

/// Returns the active protagonist display name (`Jason`, `Lucia`, or hex hash).
fn active_protagonist_name(g: &Game<'_>) -> String {
    let player_idx = unsafe { g.call_by_hash(HASH_GET_PLAYER_INDEX, &Args::new(), 1) }
        .map(|r| r.i32())
        .unwrap_or(0);
    let mut a = Args::new();
    a.i32(player_idx);
    let char_hash = unsafe { g.call_by_hash(HASH_VI_GET_PLAYER_CHARACTER_HASH, &a, 1) }
        .map(|r| r.i32() as u32)
        .unwrap_or(0);
    match char_hash {
        CHAR_HASH_JASON => String::from("Jason"),
        CHAR_HASH_LUCIA => String::from("Lucia"),
        0 => String::from("Player"),
        h => format!("Player ({h:#010x})"),
    }
}

/// Strips security flags and registers `veh` as the active protagonist's owned personal vehicle.
/// Never calls `SET_ENTITY_AS_MISSION_ENTITY` (known null-write crash on GTA VI build 1.0.2.1).
fn register_vehicle_as_personal(
    g: &Game<'_>,
    state: &Rc<RefCell<State>>,
    veh: &Vehicle<'_>,
    is_seated: bool,
) -> Result<(String, String)> {
    let h: ScriptHandle = veh.handle()?;
    let name = veh
        .model()
        .map(|m| vehicle_label(g, m))
        .unwrap_or_else(|_| String::from("Vehicle"));
    let owner = active_protagonist_name(g);

    // 1. Release previous registered vehicle (if different) and remove old personal-vehicle blip.
    let (prev_handle, prev_blip) = {
        let mut st = state.borrow_mut();
        (st.registered_handle.take(), st.registered_blip.take())
    };
    if let Some(blip) = prev_blip {
        let _ = g.remove_blip(blip);
    }
    if let Some(old_h) = prev_handle {
        if old_h != h {
            let mut a = Args::new();
            a.handle(old_h).bool(false);
            let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_IS_CONSIDERED_BY_PLAYER, &a, 0) };
            let mut b = Args::new();
            b.handle(old_h).bool(false);
            let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER, &b, 0) };
            let mut c = Args::new();
            c.handle(old_h).bool(false);
            let _ = unsafe { g.call_by_hash(HASH_SET_VEHICLE_NOT_STEALABLE_AMBIENTLY, &c, 0) };
        }
    }

    // 2. Strip tracker, alarm, immobilizer, locks, stolen flag, and hotwire requirement.
    strip_vehicle_security(g, veh, is_seated)?;

    // 3. Apply verified GTA VI ownership, player-considered, garage-save, and anti-theft flags.
    let owned_ok = {
        let mut a = Args::new();
        a.handle(h).bool(true);
        unsafe { g.call_by_hash(HASH_SET_VEHICLE_HAS_BEEN_OWNED_BY_PLAYER, &a, 0) }.is_some()
    };
    let considered_ok = {
        let mut a = Args::new();
        a.handle(h).bool(true);
        unsafe { g.call_by_hash(HASH_SET_VEHICLE_IS_CONSIDERED_BY_PLAYER, &a, 0) }.is_some()
    };
    let garage_ok = {
        let mut a = Args::new();
        a.handle(h).bool(true);
        unsafe { g.call_by_hash(HASH_SET_VEHICLE_CAN_SAVE_IN_GARAGE, &a, 0) }.is_some()
    };
    let hotwire_ok = {
        let mut a = Args::new();
        a.handle(h).bool(false);
        unsafe { g.call_by_hash(HASH_SET_VEHICLE_NEEDS_TO_BE_HOTWIRED, &a, 0) }.is_some()
    };
    let protect_ok = {
        let mut a = Args::new();
        a.handle(h).bool(true);
        unsafe { g.call_by_hash(HASH_SET_VEHICLE_NOT_STEALABLE_AMBIENTLY, &a, 0) }.is_some()
    };

    // 4. Attach a map blip so the player can always locate their registered personal vehicle.
    let blip = g
        .waypoint_blip_type()
        .ok()
        .or_else(|| g.blip_types().into_iter().next())
        .and_then(|kind| g.add_blip_on_vehicle(kind, veh).ok());
    if let Some(b) = blip {
        let _ = g.set_blip_name(b, &format!("Personal Vehicle ({owner})"));
    }

    let clear_wanted = {
        let mut st = state.borrow_mut();
        st.stripped_count = st.stripped_count.saturating_add(1);
        st.registered_handle = Some(h);
        st.registered_name = Some(name.clone());
        st.registered_owner = Some(owner.clone());
        st.registered_blip = blip;
        st.clear_wanted_on_strip
    };

    if clear_wanted {
        if let Ok(me) = g.player() {
            let _ = me.clear_wanted_level();
        }
    }

    viper::log!(
        "vehicle-tracker-remover: registered personal vehicle '{}' for {} (owned={}, considered={}, garage_save={}, no_hotwire={}, anti_steal={}, blip={})",
        name,
        owner,
        owned_ok,
        considered_ok,
        garage_ok,
        hotwire_ok,
        protect_ok,
        blip.is_some()
    );

    Ok((name, owner))
}

fn register_current_or_nearest(g: &Game<'_>, state: &Rc<RefCell<State>>) -> Result<()> {
    let done = with_target_vehicle(g, |v, is_seated| {
        register_vehicle_as_personal(g, state, v, is_seated)
    });

    match done {
        Some(Ok((name, owner))) => {
            let _ = g.notify(&format!("Registered as {owner}'s Personal Vehicle: {name}"));
            Ok(())
        }
        Some(Err(e)) => {
            viper::log!("vehicle-tracker-remover: register personal vehicle failed: {e}");
            let _ = g.notify(&format!("Could not register vehicle: {e}"));
            Ok(())
        }
        None => {
            let _ = g.notify("No vehicle found within 25m");
            Ok(())
        }
    }
}

/// Runs `f` on the player's current vehicle, or the nearest vehicle within 25 m.
fn with_target_vehicle<R>(g: &Game<'_>, f: impl FnOnce(&Vehicle<'_>, bool) -> R) -> Option<R> {
    let me = g.player().ok()?;
    if let Ok(Some(v)) = me.vehicle() {
        return Some(f(&v, true));
    }
    let pos = me.position().ok()?;
    let max_d2 = NEAREST_VEHICLE_RADIUS_M * NEAREST_VEHICLE_RADIUS_M;
    let mut best: Option<(f32, Vehicle<'_>)> = None;
    for v in g.vehicles() {
        if let Ok(vp) = v.position() {
            let dx = vp.x - pos.x;
            let dy = vp.y - pos.y;
            let dz = vp.z - pos.z;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= max_d2 && best.as_ref().map_or(true, |(bd, _)| d2 < *bd) {
                best = Some((d2, v));
            }
        }
    }
    best.map(|(_, v)| f(&v, false))
}

fn vehicle_label(g: &Game<'_>, model: Model) -> String {
    let h = model.hash();
    for vm in g.vehicle_models() {
        if vm.model.hash() == h {
            return vm.label();
        }
    }
    format!("Vehicle {:#010x}", h as u32)
}

fn strip_current_or_nearest(g: &Game<'_>, state: &Rc<RefCell<State>>, silent_if_none: bool) -> Result<()> {
    let clear_wanted = state.borrow().clear_wanted_on_strip;
    let done = with_target_vehicle(g, |v, is_seated| {
        let name = v
            .model()
            .map(|m| vehicle_label(g, m))
            .unwrap_or_else(|_| String::from("Vehicle"));
        let res = strip_vehicle_security(g, v, is_seated);
        (name, is_seated, res)
    });

    match done {
        Some((name, is_seated, Ok(()))) => {
            {
                let mut st = state.borrow_mut();
                st.stripped_count = st.stripped_count.saturating_add(1);
            }
            if clear_wanted {
                if let Ok(me) = g.player() {
                    let _ = me.clear_wanted_level();
                }
            }
            let scope = if is_seated { "current" } else { "nearest" };
            let _ = g.notify(&format!("Tracker & immobilizer stripped ({scope}): {name}"));
            Ok(())
        }
        Some((name, _, Err(e))) => {
            viper::log!("vehicle-tracker-remover: failed on {name}: {e}");
            let _ = g.notify(&format!("Could not strip {name}: {e}"));
            Ok(())
        }
        None => {
            if !silent_if_none {
                let _ = g.notify("No vehicle found within 25m");
            }
            Ok(())
        }
    }
}

fn strip_all_nearby(g: &Game<'_>, state: &Rc<RefCell<State>>) -> Result<()> {
    let me = g.player()?;
    let pos = me.position()?;
    let max_d2 = NEAREST_VEHICLE_RADIUS_M * NEAREST_VEHICLE_RADIUS_M;
    let mut count = 0u32;

    for v in g.vehicles() {
        if let Ok(vp) = v.position() {
            let dx = vp.x - pos.x;
            let dy = vp.y - pos.y;
            let dz = vp.z - pos.z;
            if dx * dx + dy * dy + dz * dz <= max_d2 {
                if strip_vehicle_security(g, &v, false).is_ok() {
                    count += 1;
                }
            }
        }
    }

    if count > 0 {
        {
            let mut st = state.borrow_mut();
            st.stripped_count = st.stripped_count.saturating_add(count);
        }
        if state.borrow().clear_wanted_on_strip {
            let _ = me.clear_wanted_level();
        }
        let _ = g.notify(&format!("Stripped trackers & unlocked {count} nearby vehicle(s)"));
    } else {
        let _ = g.notify("No vehicles within 25m");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// F10 Menu
// ---------------------------------------------------------------------------

struct TrackerMenu {
    state: Rc<RefCell<State>>,
}

impl TrackerMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let (auto_strip, clear_wanted, reg_detail) = {
            let st = self.state.borrow();
            let reg = match (&st.registered_name, &st.registered_owner) {
                (Some(n), Some(o)) => format!("{o}: {n}"),
                _ => active_protagonist_name(g),
            };
            (st.auto_strip_on_enter, st.clear_wanted_on_strip, reg)
        };
        let target_info = with_target_vehicle(g, |v, is_seated| {
            let name = v
                .model()
                .map(|m| vehicle_label(g, m))
                .unwrap_or_else(|_| String::from("Vehicle"));
            let status = read_security_status(g, v);
            (name, is_seated, status)
        });

        let (title, target_detail, status_detail, status_desc) = match target_info {
            Some((name, is_seated, Some(sec))) => {
                let where_tag = if is_seated { "Seated" } else { "Nearest" };
                let lock_str = if sec.lock_status <= 1 { "Unlocked" } else { "Locked" };
                let stolen_str = if sec.stolen { "STOLEN" } else { "Clean" };
                let alarm_str = if sec.alarm_active { "ALARM ON" } else { "Off" };
                let eng_str = if sec.engine_on { "On" } else { "Off" };
                let drv_str = if sec.driveable { "Yes" } else { "Immobilized" };
                (
                    format!("Tracker Remover ({name})"),
                    format!("{where_tag}: {name}"),
                    format!("{stolen_str} / {lock_str}"),
                    format!(
                        "Stolen: {stolen_str} | Alarm: {alarm_str} | Doors: {lock_str} | Driveable: {drv_str} | Engine: {eng_str}"
                    ),
                )
            }
            Some((name, is_seated, None)) => {
                let where_tag = if is_seated { "Seated" } else { "Nearest" };
                (
                    format!("Tracker Remover ({name})"),
                    format!("{where_tag}: {name}"),
                    String::from("Unknown"),
                    String::from("Could not read security flags for target vehicle"),
                )
            }
            None => (
                String::from("Tracker Remover (No Vehicle)"),
                String::from("None within 25m"),
                String::from("--"),
                String::from("Enter or stand within 25m of a vehicle to inspect its security state"),
            ),
        };

        let rows: Vec<Row> = vec![
            Row::action("Strip Tracker & Immobilizer Now")
                .detail(target_detail)
                .description(
                    "Clears stolen flag, alarm, immobilizer, locks, wanted trigger, and starts the engine",
                ),
            Row::action("Register as Personal Vehicle")
                .detail(reg_detail)
                .description(
                    "Strips tracker/alarm/hotwire, marks vehicle owned & garage-saveable for active protagonist, replaces prior PV, and adds a map blip",
                ),
            Row::toggle("Auto-Strip on Vehicle Enter", auto_strip)
                .description("Automatically strips tracker, alarm, and immobilizer whenever you enter any vehicle"),
            Row::toggle("Clear Wanted Level on Strip", clear_wanted)
                .description("Also clears your police wanted level when stripping a vehicle"),
            Row::action("Strip & Unlock All Nearby (25m)")
                .detail("25m")
                .description("Disables alarms, immobilizers, and door locks on every vehicle within 25 metres"),
            Row::action("Vehicle Security Status")
                .detail(status_detail)
                .description(status_desc),
        ];

        Page::new(PAGE_MAIN, title, rows)
    }

    fn refresh(&self, g: &Game<'_>, menu: &mut Menu) {
        let page = self.build_main(g);
        if let Some(p) = menu.page_mut() {
            p.set_rows(page.rows);
        }
    }
}

impl MenuHandler for TrackerMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STRIP_NOW,
            } => {
                let _ = strip_current_or_nearest(g, &self.state, false);
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_REGISTER_PV,
            } => {
                let _ = register_current_or_nearest(g, &self.state);
                self.refresh(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_AUTO_STRIP,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.auto_strip_on_enter = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Auto-Strip on Enter: ON"
                } else {
                    "Auto-Strip on Enter: OFF"
                });
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_CLEAR_WANTED,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.clear_wanted_on_strip = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Clear Wanted on Strip: ON"
                } else {
                    "Clear Wanted on Strip: OFF"
                });
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STRIP_NEARBY,
            } => {
                let _ = strip_all_nearby(g, &self.state);
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STATUS,
            } => {
                self.refresh(g, menu);
            }
            _ => {}
        }
        Ok(())
    }
}

fn register(m: &mut Mod) {
    m.author("VIper").description(
        "Strips anti-theft trackers, immobilizers, alarms, locks, and stolen flags, and registers any vehicle as your protagonist's Personal Vehicle.",
    );

    let state = Rc::new(RefCell::new(State::new()));

    let s_start = Rc::clone(&state);
    m.on_start(move |g| {
        s_start.borrow_mut().load(g);
        viper::log!("vehicle-tracker-remover v0.2.0 ready");
        Ok(())
    });

    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        let blip = s_unload.borrow_mut().registered_blip.take();
        if let Some(b) = blip {
            let _ = g.remove_blip(b);
        }
        Ok(())
    });

    // Auto-Strip on Enter event handler
    let s_ev = Rc::clone(&state);
    m.on_game_event(move |g, ev| {
        if let GameEvent::EnteredVehicle { vehicle, .. } = ev {
            let (auto_strip, clear_wanted) = {
                let st = s_ev.borrow();
                (st.auto_strip_on_enter, st.clear_wanted_on_strip)
            };
            if auto_strip {
                if strip_vehicle_security(g, &vehicle, true).is_ok() {
                    {
                        let mut st = s_ev.borrow_mut();
                        st.stripped_count = st.stripped_count.saturating_add(1);
                    }
                    if clear_wanted {
                        if let Ok(me) = g.player() {
                            let _ = me.clear_wanted_level();
                        }
                    }
                    let name = vehicle
                        .model()
                        .map(|m| vehicle_label(g, m))
                        .unwrap_or_else(|_| String::from("Vehicle"));
                    let _ = g.notify(&format!("Auto-stripped tracker & immobilizer: {name}"));
                }
            }
        }
        Ok(())
    });

    let s_strip = Rc::clone(&state);
    m.action("strip_tracker", Key::None, move |g| {
        strip_current_or_nearest(g, &s_strip, false)
    });

    let s_reg = Rc::clone(&state);
    m.action("register_personal_vehicle", Key::None, move |g| {
        register_current_or_nearest(g, &s_reg)
    });

    let s_auto = Rc::clone(&state);
    m.action("toggle_auto_strip", Key::None, move |g| {
        let on = {
            let mut st = s_auto.borrow_mut();
            st.auto_strip_on_enter = !st.auto_strip_on_enter;
            st.save(g);
            st.auto_strip_on_enter
        };
        g.notify(if on {
            "Auto-Strip on Enter: ON"
        } else {
            "Auto-Strip on Enter: OFF"
        })
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F10, TrackerMenu { state: s_menu });
}
