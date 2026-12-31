//! Repair Weapon Wheel: throwables (grenades, sticky bombs, molotovs) the wheel can't select.
//!
//! In GTA V the fix for a broken throwable is to take it away and give it again
//! (`REMOVE_WEAPON_FROM_PED`, then `GIVE_WEAPON_TO_PED` with ammo, `SET_PED_AMMO`). In this game
//! weapons are inventory items. Measured 2026-12-19 (headless): the throwables are Frag Grenade,
//! Flash Grenade, Sticky Bomb and Molotov; they have no carry limit (carry kind 0), so the player
//! can hold all four, and the game removes a throwable's item once its rounds reach 0. A
//! throwable item that is in the inventory but doesn't work (one a mod or a broken save put there)
//! is replaced by a fresh one the same way GTA V does it.
//!
//! The repair reads every throwable the player carries, removes them all, and gives back the ones
//! that still have rounds, with those rounds; one chosen on the page comes back with a full supply
//! (even if the player didn't have it). Items of a limited carry kind are kept within the limit.
//! Other weapons are not touched.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use viper::__private::rt::engine;
use viper::__private::rt::layout::game::{self as layout, inventory as inv};
use viper::menu::{Page, Row};
use viper::{Error, Game, Player, Result, Weapon};

/// The Repair Weapon Wheel page.
pub const PAGE: u32 = 441;

/// The throwables of this game (item hashes; their names in English): Frag Grenade, Flash Grenade,
/// Sticky Bomb, Molotov. Measured from the game's item list, 2026-12-19 (the weapon group field
/// doesn't tell them apart in this build).
pub const THROWN: [u32; 4] = [0xC24E_18BF, 0x82AC_E2D4, 0x25EA_E03C, 0x517A_B3F0];
/// Rounds given back to a chosen throwable when the game reports no maximum.
const FALLBACK_ROUNDS: u32 = 10;

/// A throwable the game defines, and what the player has of it.
pub struct Throwable {
    pub weapon: Weapon,
    pub name: String,
    pub kind: u32,
    pub has: bool,
    pub rounds: u32,
}

/// The carry kind of a weapon (1, 2 and 3 have limits), 0 if its data isn't loaded.
pub fn carry_kind(hash: u32) -> u32 {
    // SAFETY: the game's own lookup and its info objects, read only; every pointer is checked.
    unsafe {
        let find: extern "C" fn(u32) -> usize = core::mem::transmute(viper::__private::rt::link::game_addr(layout::WEAPON_INFO_FIND.rva));
        let info = find(hash);
        if info == 0 {
            return 0;
        }
        let shared = engine::rd::<usize>(info + layout::WEAPON_INFO_WEAPON);
        if shared == 0 {
            return 0;
        }
        let data = engine::rd::<usize>(shared + layout::WEAPON_INFO_DATA);
        if data == 0 {
            return 0;
        }
        engine::rd::<u32>(data + layout::WEAPON_DATA_CARRY_KIND)
    }
}

/// The player's carry limit for `kind` (`None`: no limit).
fn carry_limit(me: &Player<'_>, kind: u32) -> Option<u32> {
    if !(1..=3).contains(&kind) {
        return None;
    }
    // SAFETY: the player's own inventory, read only.
    unsafe {
        let inventory = engine::inventory(me.address());
        if inventory == 0 {
            return None;
        }
        let v = engine::rd::<i32>(inventory + inv::QUERY + inv::CARRY_LIMITS[kind as usize - 1]);
        engine::carry_unlifted(v).filter(|_| v < engine::CARRY_LIFT).map(|v| v as u32)
    }
}

/// Every throwable the game defines, with what the player carries.
pub fn throwables(g: &Game<'_>) -> Result<Vec<Throwable>> {
    let me = g.player()?;
    let mut out = Vec::new();
    for w in engine::weapon_items() {
        if !THROWN.contains(&w.hash) {
            continue;
        }
        let weapon = Weapon::from_hash(w.hash);
        let has = me.has_weapon(weapon).unwrap_or(false);
        let rounds = if has { me.ammo(weapon).unwrap_or(0) } else { 0 };
        let name = g
            .weapons()
            .into_iter()
            .find(|m| m.weapon == weapon)
            .map(|m| m.label())
            .unwrap_or_else(|| format!("{:#010x}", w.hash));
        out.push(Throwable { weapon, name, kind: carry_kind(w.hash), has, rounds });
    }
    Ok(out)
}

/// The page: the repair, then every throwable (choosing one makes it the one kept, with a full
/// supply).
pub fn page(g: &Game<'_>) -> Result<Page> {
    let mut rows = alloc::vec![Row::action("Repair Weapon Wheel").id("repair").description(String::from(
        "Removes throwables that have no rounds left or don't fit, and gives the rest back with their rounds. Other weapons \
         stay as they are.",
    ))];
    for t in throwables(g)? {
        let detail = if t.has { format!("{} left", t.rounds) } else { String::from("-") };
        rows.push(
            Row::action(t.name)
                .detail(detail)
                .description(String::from("Repair, keeping this throwable first and filling it up.")),
        );
    }
    Ok(Page::new(PAGE, String::from("Repair Weapon Wheel"), rows).key("weapon_repair"))
}

/// The throwable on row `row` of the page (row 0 is the repair) was chosen; returns the message to
/// show.
pub fn picked(g: &Game<'_>, row: usize) -> Result<String> {
    let chosen = throwables(g)?.into_iter().nth(row.wrapping_sub(1)).ok_or(Error::NotFound)?;
    repair(g, Some(chosen.weapon))
}

/// The repair: see the module docs. `chosen` is kept first and given a full supply.
pub fn repair(g: &Game<'_>, chosen: Option<Weapon>) -> Result<String> {
    let me = g.player()?;
    let all = throwables(g)?;
    let mut carried: Vec<&Throwable> = all.iter().filter(|t| t.has || Some(t.weapon) == chosen).collect();
    if carried.is_empty() {
        return Err(Error::Refused("you carry no throwables"));
    }
    // Kept first: the chosen one, then the most rounds.
    carried.sort_by_key(|t| (Some(t.weapon) != chosen, core::cmp::Reverse(t.rounds)));
    let mut kept: Vec<(Weapon, u32, String)> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut per_kind: [u32; 4] = [0; 4];
    for t in &carried {
        let room = carry_limit(&me, t.kind).is_none_or(|l| per_kind[t.kind.min(3) as usize] < l);
        let wanted = Some(t.weapon) == chosen || t.rounds > 0;
        if wanted && room {
            per_kind[t.kind.min(3) as usize] += 1;
            let rounds = if Some(t.weapon) == chosen {
                me.max_ammo(t.weapon).ok().filter(|&m| m > 0).unwrap_or(FALLBACK_ROUNDS)
            } else {
                t.rounds
            };
            kept.push((t.weapon, rounds, t.name.clone()));
        } else if t.has {
            dropped.push(t.name.clone());
        }
    }
    // Every carried throwable goes, then the kept ones come back as fresh items with their rounds.
    for t in carried.iter().filter(|t| t.has) {
        let _ = me.remove_weapon(t.weapon);
    }
    let gives = kept.clone();
    viper::log!(
        "weapon wheel repair: removed {} throwable(s) ({}), giving back {:?}",
        carried.iter().filter(|t| t.has).count(),
        dropped.join(", "),
        gives.iter().map(|(w, r, n)| (n.as_str(), w.hash(), *r)).collect::<Vec<_>>()
    );
    // The removal is a request the inventory applies a moment later: give back after it.
    let mut left = gives;
    let mut tries = 0u32;
    g.every(400, move |g| {
        let me = g.player()?;
        tries += 1;
        left.retain(|(w, rounds, name)| {
            // Not gone yet (a removal request the inventory hasn't applied): wait, up to ~6 s.
            if me.has_weapon(*w).unwrap_or(true) && tries < 15 {
                return true;
            }
            match me.give_weapon(*w, *rounds) {
                Ok(()) => {
                    viper::log!("weapon wheel repair: gave back {name} with {rounds}");
                    false
                }
                Err(Error::ModelStreaming) => true,
                Err(e) => {
                    viper::log!("weapon wheel repair: {name} refused: {e:?}");
                    false
                }
            }
        });
        Ok(if left.is_empty() { viper::Flow::Stop } else { viper::Flow::Continue })
    });
    let names: Vec<&str> = kept.iter().map(|(_, _, n)| n.as_str()).collect();
    Ok(if dropped.is_empty() {
        format!("Weapon wheel repaired: {}.", names.join(", "))
    } else {
        format!("Weapon wheel repaired: kept {}; removed {} (no rounds or no room).", names.join(", "), dropped.join(", "))
    })
}
