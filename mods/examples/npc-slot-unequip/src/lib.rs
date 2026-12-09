//! NPC Slot Unequip v0.2.1: mass-unequip selected clothing slots (Head, Face, Hair, Torso, Legs,
//! Underwear, Footwear, Accessories, plus Other / Unmapped NPC Clothing) across nearby NPCs (and
//! optionally the player), with body/skin protection via the game's KINDS table, live catalog
//! refresh for newly-streamed NPCs, Revert All, and Auto-Load on startup.
//!
//! Press **F8** (rebindable in VIper's Key Bindings tab or `mods/viper_npc_slot_unequip.toml`) to
//! open the menu.

#![no_std]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::appearance::{Item as OutfitItem, Outfit};
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Game, Key, Mod, Ped, Result, TaskId};
use viper_rt::engine::rd;
use viper_rt::link::game_addr;
use viper_rt::sys;

viper::register!(register);

const MAIN: u32 = 0;
const ROW_AUTO: usize = 0;
const ROW_SLOT_BASE: usize = 1; // rows 1..=9 (9 slots incl. Other/NPC-Only)
const ROW_APPLY_NOW: usize = 10;
const ROW_REVERT_ALL: usize = 11;
const ROW_RADIUS: usize = 12;
const ROW_INCLUDE_PLAYER: usize = 13;
const ROW_AUTOLOAD: usize = 14;
const ROW_KEEP_ACCESSORY: usize = 15;
const ROW_FORCE_CUTSCENE: usize = 16;
const ROW_CLEAR: usize = 17;

const RADII: [f32; 4] = [25.0, 50.0, 100.0, 150.0];
const TICK_MS: u64 = 200;
const MAX_PEDS_PER_TICK: usize = 24;
const MAX_CACHE_ENTRIES: usize = 512;
const MAX_ORIGINALS: usize = 128;
const RESCAN_TICKS: u32 = 25; // every 5s clear processed cache to catch late-streamed outfits

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Slot {
    Head = 0,
    Face = 1,
    Hair = 2,
    Torso = 3,
    Legs = 4,
    Underwear = 5,
    Footwear = 6,
    Accessories = 7,
    Other = 8,
}

impl Slot {
    const ALL: [Slot; 9] = [
        Slot::Head,
        Slot::Face,
        Slot::Hair,
        Slot::Torso,
        Slot::Legs,
        Slot::Underwear,
        Slot::Footwear,
        Slot::Accessories,
        Slot::Other,
    ];

    const fn bit(self) -> u16 {
        1u16 << (self as u8)
    }

    const fn label(self) -> &'static str {
        match self {
            Slot::Head => "Unequip: Head (Hats / Helmets / Headphones)",
            Slot::Face => "Unequip: Face (Glasses / Masks / Piercings)",
            Slot::Hair => "Unequip: Hair & Facial Hair",
            Slot::Torso => "Unequip: Torso (Shirts / Tops / Jackets)",
            Slot::Legs => "Unequip: Legs (Pants / Shorts / Skirts)",
            Slot::Underwear => "Unequip: Underwear & Socks",
            Slot::Footwear => "Unequip: Footwear (Shoes / Boots)",
            Slot::Accessories => "Unequip: Accessories (Gloves / Jewelry / Bags)",
            Slot::Other => "Unequip: Other / NPC-Only Pieces (Female/Ambient)",
        }
    }

    const fn short(self) -> &'static str {
        match self {
            Slot::Head => "Head",
            Slot::Face => "Face",
            Slot::Hair => "Hair",
            Slot::Torso => "Torso",
            Slot::Legs => "Legs",
            Slot::Underwear => "Underwear",
            Slot::Footwear => "Footwear",
            Slot::Accessories => "Accessories",
            Slot::Other => "Other",
        }
    }
}

/// Maps a GTA VI wardrobe piece `kind` hash to one of the named slots.
fn slot_for_kind(kind: u32) -> Option<Slot> {
    match kind {
        // Head (hats, helmets, bandanas, wigs, headphones)
        0x9925_C067 // hats
        | 0x119F_1244 // helmets
        | 0xB8F8_D0AE // bandanas
        | 0x50FA_3613 // wigs
        | 0xBCC9_A791 // headphones
        => Some(Slot::Head),

        // Face (eyewear, masks, wraps, facial piercings)
        0xD49A_5421 // shades
        | 0xAA76_2282 // specs
        | 0x7A4C_DFC3 // goggles
        | 0x7505_EF42 // masks
        | 0xBF71_8B3A // wraps
        | 0x1B2A_E76C // piercings
        | 0xCC22_98F7 // piercinginvearlobes
        => Some(Slot::Face),

        // Hair (head + facial hair)
        0x864B_03AE // hair
        | 0x83BC_550A // haircolor
        | 0x8F0F_EB71 // haircapscolor
        | 0x5438_003C // hairaccs
        | 0xBF71_443E // hairpresets
        | 0x37FF_DDAF // legacyhair
        | 0x44D2_709F // beard
        | 0x435C_1AA9 // beardcolor
        | 0x129C_4311 // stubble
        | 0x01FE_84EE // stubblecolor
        | 0x1A19_EE85 // mustache
        | 0x9B1A_6338 // mustachecolor
        | 0x5A0F_0F72 // chin
        | 0xBD42_380E // chincolor
        | 0xF693_CF81 // chops
        | 0x670E_0AE9 // chopscolor
        | 0x7C50_AD43 // brows
        | 0xBC5D_1108 // browscolor
        => Some(Slot::Hair),

        // Torso (shirts, tops, jackets, full-body)
        0xB717_4333 // tshirts
        | 0xC2F6_269A // tshirt
        | 0x3F50_F104 // tanktops
        | 0x1B3E_549C // shirts
        | 0x690F_FEE0 // sweatshirts
        | 0x70D4_BE6A // hoodies
        | 0x96B7_9275 // bodice
        | 0xB82D_0DBA // jackets
        | 0xAC64_1C9A // gilets
        | 0x3459_6CE1 // basetops
        | 0xE067_789F // dress
        | 0xAC82_AD6B // fullbody
        | 0x596D_BAB8 // costume
        | 0x1FA3_2872 // swimsuit
        => Some(Slot::Torso),

        // Legs (pants, shorts, skirts)
        0x1D4C_528A // pants
        | 0x9173_11A8 // shorts
        | 0xA0E3_AB7F // skirts
        | 0x4E34_7DC1 // basebottoms
        => Some(Slot::Legs),

        // Underwear & Socks
        0x768B_C00A // undies
        | 0xA997_270C // bras
        | 0xB26E_035D // lingerie
        | 0x7B42_0F92 // socks
        => Some(Slot::Underwear),

        // Footwear (shoes, boots)
        0xD7C6_BADD // shoes
        | 0x777E_C6EF // boots
        => Some(Slot::Footwear),

        // Accessories (gloves, jewelry, bags, belts, gear)
        0xEABE_0032 // gloves
        | 0x7FE8_4E9E // watches
        | 0xE42F_A6F7 // bracelets
        | 0x192E_2C0B // braceletleft
        | 0x284F_1925 // necklaces
        | 0x7939_AA29 // rings
        | 0x8009_30D2 // bodypiercings
        | 0x30A1_9102 // bodychains
        | 0xC612_EE21 // anklets
        | 0x2BBA_24D3 // beltbuckles
        | 0xCB93_90D3 // beltattachments
        | 0xA0D2_7180 // backpacks
        | 0x9EE0_C21A // loot_bag
        | 0x36F7_8B53 // bagstraps
        | 0xE193_801E // holstersleg
        | 0x9BD3_32FB // holstersshoulder
        | 0xBC87_A0F7 // slings
        | 0xE6D5_B700 // gunstraps
        | 0xA478_703E // lights
        | 0x2558_4DB6 // camera
        | 0x93D8_D754 // towel
        => Some(Slot::Accessories),

        _ => None,
    }
}

// Read-only piece -> slot table read safely from the game's wardrobe catalog (SwissTable)
// and KINDS table (which flags body/skin/head meshes as `KIND_KEPT != 0` so we never strip them).
const PIECES_GLOBAL: u32 = 0x0AB5_66C0;
const PIECES_SITE: u32 = 0x041A_8CA2;
const PIECES_SITE_BYTES: [u8; 7] = [0x48, 0x8b, 0x0d, 0x67, 0x60, 0x85, 0x05];
const KINDS_GLOBAL: u32 = 0x0AB5_67F8;
const KINDS_SITE_COUNT: u32 = 0x011D_6061;
const KINDS_SITE_COUNT_BYTES: [u8; 7] = [0x0f, 0xb7, 0x15, 0x98, 0x07, 0x98, 0x09];
const KINDS_SITE_LIST: u32 = 0x011D_606D;
const KINDS_SITE_LIST_BYTES: [u8; 7] = [0x4c, 0x8b, 0x05, 0x84, 0x07, 0x98, 0x09];
const KIND_SIZE: usize = 40;
const KIND_KEPT: usize = 0x20;
const PIECE_SIZE: usize = 0x58;
const PIECE_PARENT: usize = 0x04;
const PIECE_KIND: usize = 0x18;

#[derive(Default)]
struct SafeMem {
    lo: usize,
    hi: usize,
}

impl SafeMem {
    fn ok(&mut self, at: usize, len: usize) -> bool {
        if !(0x1_0000..0x7FFF_FFFE_0000).contains(&at) {
            return false;
        }
        let end = at + len;
        let mut p = at;
        while p < end {
            if !(self.lo..self.hi).contains(&p) {
                match sys::query(p) {
                    Some(r) if r.readable() => (self.lo, self.hi) = (r.base, r.base + r.size),
                    _ => return false,
                }
            }
            if self.hi <= p {
                return false;
            }
            p = self.hi;
        }
        true
    }

    fn get<T: Copy>(&mut self, at: usize) -> Option<T> {
        // SAFETY: range verified committed and readable via VirtualQuery.
        self.ok(at, core::mem::size_of::<T>()).then(|| unsafe { rd(at) })
    }
}

fn load_kept_kinds(m: &mut SafeMem) -> Option<BTreeMap<u32, bool>> {
    if m.get::<[u8; 7]>(game_addr(KINDS_SITE_COUNT)) != Some(KINDS_SITE_COUNT_BYTES)
        || m.get::<[u8; 7]>(game_addr(KINDS_SITE_LIST)) != Some(KINDS_SITE_LIST_BYTES)
    {
        return None;
    }
    let list: usize = m.get(game_addr(KINDS_GLOBAL))?;
    let n = m.get::<u16>(game_addr(KINDS_GLOBAL) + 8)? as usize;
    if n == 0 || n > 0x4000 {
        return None;
    }
    let mut kept = BTreeMap::new();
    for i in 0..n {
        let Some(k) = m.get::<u32>(list + i * KIND_SIZE) else { break };
        let Some(flag) = m.get::<u8>(list + i * KIND_SIZE + KIND_KEPT) else { break };
        kept.insert(k, flag != 0);
    }
    (!kept.is_empty()).then_some(kept)
}

fn load_piece_slots() -> (BTreeMap<u32, Slot>, usize) {
    let mut m = SafeMem::default();
    let Some(site) = m.get::<[u8; 7]>(game_addr(PIECES_SITE)) else {
        return (BTreeMap::new(), 0);
    };
    if site != PIECES_SITE_BYTES {
        viper::log!("npc-slot-unequip: wardrobe catalog signature mismatch");
        return (BTreeMap::new(), 0);
    }
    let kept = load_kept_kinds(&mut m);
    let Some(t) = m.get::<usize>(game_addr(PIECES_GLOBAL)) else {
        return (BTreeMap::new(), 0);
    };
    if m.get::<u8>(t + 0x28) != Some(1) {
        return (BTreeMap::new(), 0);
    }
    let (Some(records), Some(raw_n), Some(groups)) = (
        m.get::<usize>(t + 0x10),
        m.get::<u32>(t + 0x18),
        m.get::<usize>(t + 0x20),
    ) else {
        return (BTreeMap::new(), 0);
    };
    let n = (raw_n & 0x0FFF_FFFF) as usize;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return (BTreeMap::new(), 0);
    }

    let mut recs: BTreeMap<u32, usize> = BTreeMap::new();
    for g in 0..n {
        let base = groups + g * 0xD0;
        let Some(ctrl) = m.get::<[u8; 16]>(base) else { break };
        for (i, c) in ctrl.iter().enumerate() {
            if *c >= 0x80 {
                continue;
            }
            let Some([hash, index]) = m.get::<[u32; 2]>(base + 0x10 + 12 * i) else { continue };
            let rec = records + index as usize * PIECE_SIZE;
            if (index as usize) < n * 16 && m.get::<u32>(rec) == Some(hash) {
                recs.insert(hash, rec);
            }
        }
    }

    let mut slots = BTreeMap::new();
    let mut other_count = 0usize;
    let mut protected_body = 0usize;
    let mut unknown_clothing_kinds: Vec<u32> = Vec::new();
    for (&hash, &rec) in &recs {
        let mut at = Some(rec);
        for _ in 0..8 {
            let Some(r) = at else { break };
            if let Some(k) = m.get::<u32>(r + PIECE_KIND) {
                if k != 0 {
                    if let Some(s) = slot_for_kind(k) {
                        slots.insert(hash, s);
                    } else if kept.as_ref().and_then(|km| km.get(&k).copied()) == Some(false) {
                        // Explicitly marked by the game as removable clothing (NOT body/skin).
                        slots.insert(hash, Slot::Other);
                        other_count += 1;
                        if unknown_clothing_kinds.len() < 24 && !unknown_clothing_kinds.contains(&k) {
                            unknown_clothing_kinds.push(k);
                        }
                    } else {
                        // Body part / skin / core mesh (`KIND_KEPT != 0`) — never strip!
                        protected_body += 1;
                    }
                    break;
                }
            }
            at = m
                .get::<u32>(r + PIECE_PARENT)
                .filter(|h| *h != 0)
                .and_then(|h| recs.get(&h).copied());
        }
    }
    viper::log!(
        "npc-slot-unequip: indexed {} / {} pieces ({} other-clothing, {} protected body/skin; kinds_table={}; other kinds: {:08X?})",
        slots.len(),
        recs.len(),
        other_count,
        protected_body,
        kept.is_some(),
        unknown_clothing_kinds
    );
    (slots, recs.len())
}

struct State {
    auto_strip: bool,
    slot_mask: u16,
    radius_idx: usize,
    include_player: bool,
    autoload: bool,
    keep_one_accessory: bool,
    force_cutscene: bool,
    piece_slots: Option<BTreeMap<u32, Slot>>,
    catalog_count: usize,
    /// Maps raw ped script handle -> last applied `slot_mask` so each NPC is stripped once per pass.
    processed: BTreeMap<[u64; 2], u16>,
    /// Original outfit snapshots for Revert All.
    originals: BTreeMap<[u64; 2], Vec<OutfitItem>>,
    tick_counter: u32,
    task: Option<TaskId>,
}

impl State {
    fn new() -> Self {
        Self {
            auto_strip: false,
            slot_mask: 0,
            radius_idx: 1, // 50m
            include_player: false,
            autoload: true,
            keep_one_accessory: true,
            force_cutscene: false,
            piece_slots: None,
            catalog_count: 0,
            processed: BTreeMap::new(),
            originals: BTreeMap::new(),
            tick_counter: 0,
            task: None,
        }
    }

    fn save(&self, g: &Game<'_>) {
        let s = g.store();
        let _ = s.set("npc_unequip.autoload", self.autoload);
        let _ = s.set("npc_unequip.auto_strip", self.auto_strip);
        let _ = s.set("npc_unequip.slot_mask", self.slot_mask as i64);
        let _ = s.set("npc_unequip.radius_idx", self.radius_idx as i64);
        let _ = s.set("npc_unequip.include_player", self.include_player);
        let _ = s.set("npc_unequip.keep_one_accessory", self.keep_one_accessory);
        let _ = s.set("npc_unequip.force_cutscene", self.force_cutscene);
    }

    fn load_saved(&mut self, g: &Game<'_>) -> bool {
        let s = g.store();
        let autoload = s.get_bool("npc_unequip.autoload").unwrap_or(false);
        self.autoload = autoload;
        if !autoload {
            return false;
        }
        self.auto_strip = s.get_bool("npc_unequip.auto_strip").unwrap_or(false);
        if let Some(m) = s.get_i64("npc_unequip.slot_mask") {
            self.slot_mask = (m as u16) & 0x01FF;
        }
        if let Some(r) = s.get_i64("npc_unequip.radius_idx") {
            self.radius_idx = (r as usize).min(RADII.len() - 1);
        }
        self.include_player = s.get_bool("npc_unequip.include_player").unwrap_or(false);
        self.keep_one_accessory = s.get_bool("npc_unequip.keep_one_accessory").unwrap_or(true);
        self.force_cutscene = s.get_bool("npc_unequip.force_cutscene").unwrap_or(false);
        self.auto_strip && self.slot_mask != 0
    }

    fn ensure_catalog(&mut self) {
        if self.piece_slots.is_none() {
            let (slots, count) = load_piece_slots();
            self.piece_slots = Some(slots);
            self.catalog_count = count;
        }
    }

    fn refresh_catalog_if_changed(&mut self) {
        let (slots, count) = load_piece_slots();
        if count != self.catalog_count && !slots.is_empty() {
            self.piece_slots = Some(slots);
            self.catalog_count = count;
            self.processed.clear();
        }
    }

    fn radius(&self) -> f32 {
        RADII[self.radius_idx.min(RADII.len() - 1)]
    }

    fn slot_enabled(&self, slot: Slot) -> bool {
        self.slot_mask & slot.bit() != 0
    }

    fn set_slot(&mut self, slot: Slot, on: bool) {
        if on {
            self.slot_mask |= slot.bit();
        } else {
            self.slot_mask &= !slot.bit();
        }
    }

    fn title(&self) -> String {
        if self.slot_mask == 0 {
            return format!("NPC Slot Unequip ({:.0}m)", self.radius());
        }
        let mut names: Vec<&'static str> = Vec::new();
        for s in Slot::ALL {
            if self.slot_enabled(s) {
                names.push(s.short());
            }
        }
        let mode = if self.auto_strip { "AUTO" } else { "MANUAL" };
        format!("NPC Unequip [{mode} {:.0}m: {}]", self.radius(), names.join(", "))
    }

    fn build_rows(&self) -> Vec<Row> {
        let mut rows = Vec::with_capacity(16);
        rows.push(
            Row::toggle("Auto-Strip Nearby NPCs", self.auto_strip)
                .description("Fast continuous scan (200ms) that unequips selected slots on NPCs in radius"),
        );
        for s in Slot::ALL {
            rows.push(
                Row::toggle(s.label(), self.slot_enabled(s))
                    .description(if s == Slot::Other {
                        "Strips female/ambient NPC pieces not in the player wardrobe categories"
                    } else {
                        "Toggle to strip this clothing slot from target peds"
                    }),
            );
        }
        rows.push(
            Row::action("Apply to Nearby NPCs Now")
                .description("One-shot sweep of all NPCs within radius right now"),
        );
        rows.push(
            Row::action(format!("Revert All Modified NPCs ({})", self.originals.len()))
                .description("Stops Auto-Strip and restores saved outfits on nearby modified NPCs"),
        );
        rows.push(
            Row::action(format!("Scan Radius: {:.0} m (click to cycle)", self.radius()))
                .description("Cycles scan radius between 25m, 50m, 100m, and 150m"),
        );
        rows.push(
            Row::toggle("Include Player", self.include_player)
                .description("Also apply selected slot unequips to your own character"),
        );
        rows.push(
            Row::toggle("Auto-Load Settings on Startup", self.autoload)
                .description("Saves your toggles and automatically resumes Auto-Strip on next launch"),
        );
        rows.push(
            Row::toggle("Keep 1 Tiny Accessory (Anti-Fallback)", self.keep_one_accessory)
                .description("Spares 1 necklace/accessory so GTA VI does not reset Lucia/Jason to fallback clothes"),
        );
        rows.push(
            Row::toggle("Force Re-Strip in Cutscenes", self.force_cutscene)
                .description("Skips the 5s cooldown during cutscenes to keep re-stripping cutscene/companion outfits"),
        );
        rows.push(
            Row::action("Clear All Selections")
                .description("Turns off Auto-Strip and unchecks every slot"),
        );
        rows
    }
}

enum StripOutcome {
    /// Outfit not ready yet (e.g. still streaming) — retry on a future tick.
    NotReady,
    /// Outfit loaded and nothing matched `slot_mask`.
    NoMatch,
    /// Modified and queued `outfit.apply`.
    Modified,
}

/// Removes every item matching `slot_mask` from `ped`.
/// Never empties the outfit completely (the game resets an empty outfit back to defaults).
fn strip_ped(
    g: &Game<'_>,
    ped: &Ped<'_>,
    key: [u64; 2],
    slot_mask: u16,
    keep_one_accessory: bool,
    piece_slots: &BTreeMap<u32, Slot>,
    originals: &mut BTreeMap<[u64; 2], Vec<OutfitItem>>,
) -> Result<StripOutcome> {
    if slot_mask == 0 || !ped.is_alive() {
        return Ok(StripOutcome::NoMatch);
    }
    let outfit = Outfit::of(g, ped)?;
    let items = outfit.items(g);
    if items.len() <= 1 {
        outfit.release(g);
        return Ok(StripOutcome::NotReady);
    }

    let mut total_clothing = 0usize;
    let mut to_remove: Vec<(u32, Slot)> = Vec::new();
    for item in &items {
        // Only remove pieces explicitly classified as clothing (including Slot::Other,
        // which strictly requires KIND_KEPT == 0). Unclassified / body / skin meshes are
        // never stripped so characters never turn invisible.
        if let Some(&slot) = piece_slots.get(&item.hash) {
            if slot != Slot::Hair {
                total_clothing += 1;
            }
            if slot_mask & slot.bit() != 0 {
                to_remove.push((item.hash, slot));
            }
        }
    }

    if to_remove.is_empty() {
        outfit.release(g);
        return Ok(StripOutcome::NoMatch);
    }

    // Anti-fallback: GTA VI resets a ped (especially Lucia/Jason) to default minimum clothes
    // (blue jeans + black tank top) if 0 non-body clothing items remain in the outfit.
    // Spare 1 smallest piece (preferring Accessories like a necklace/ring/watch) to prevent that!
    let removing_clothing = to_remove.iter().filter(|(_, s)| *s != Slot::Hair).count();
    if keep_one_accessory && total_clothing > 0 && removing_clothing >= total_clothing {
        let spare_idx = to_remove
            .iter()
            .position(|(_, s)| *s == Slot::Accessories)
            .or_else(|| to_remove.iter().position(|(_, s)| *s == Slot::Face))
            .or_else(|| to_remove.iter().position(|(_, s)| *s == Slot::Head))
            .or_else(|| to_remove.iter().position(|(_, s)| *s == Slot::Footwear))
            .or_else(|| to_remove.iter().rposition(|(_, s)| *s != Slot::Hair));
        if let Some(idx) = spare_idx {
            to_remove.remove(idx);
        }
    }

    // Also never empty the entire outfit.
    if to_remove.len() >= items.len() {
        to_remove.truncate(items.len() - 1);
    }
    if to_remove.is_empty() {
        outfit.release(g);
        return Ok(StripOutcome::NoMatch);
    }

    // Snapshot original outfit before first modification so Revert All can restore it.
    if !originals.contains_key(&key) {
        if originals.len() >= MAX_ORIGINALS {
            if let Some(&first_k) = originals.keys().next() {
                originals.remove(&first_k);
            }
        }
        originals.insert(key, items);
    }

    let mut removed = 0usize;
    for (hash, _) in to_remove {
        if outfit.remove(g, hash).is_ok() {
            removed += 1;
        }
    }

    let ok = if removed > 0 {
        outfit.apply(g, ped, |_g, _res| Ok(())).is_ok()
    } else {
        false
    };
    outfit.release(g);
    Ok(if ok {
        StripOutcome::Modified
    } else {
        StripOutcome::NotReady
    })
}

fn revert_all(g: &Game<'_>, st: &mut State) -> usize {
    let Ok(me) = g.player() else {
        return 0;
    };
    let Ok(pos) = me.position() else {
        return 0;
    };
    let mut restored = 0usize;

    let try_restore = |ped: &Ped<'_>, orig_items: &[OutfitItem]| -> bool {
        let Ok(outfit) = Outfit::new(g) else {
            return false;
        };
        for item in orig_items {
            let _ = outfit.add(g, *item);
        }
        let ok = outfit.apply(g, ped, |_g, _res| Ok(())).is_ok();
        outfit.release(g);
        ok
    };

    if let Ok(h) = me.entity().handle() {
        if let Some(items) = st.originals.remove(&h.0) {
            if try_restore(&me, &items) {
                restored += 1;
            }
        }
    }

    for ped in g.peds_near(pos, 250.0) {
        let Ok(h) = ped.entity().handle() else {
            continue;
        };
        if let Some(items) = st.originals.remove(&h.0) {
            if try_restore(&ped, &items) {
                restored += 1;
            }
        }
    }

    st.originals.clear();
    st.processed.clear();
    restored
}

fn sweep_nearby(g: &Game<'_>, st: &mut State, limit: usize) -> (usize, usize) {
    st.ensure_catalog();
    if st.slot_mask == 0 {
        return (0, 0);
    }
    let Some(piece_slots) = st.piece_slots.as_ref().cloned() else {
        return (0, 0);
    };
    let Ok(me) = g.player() else {
        return (0, 0);
    };
    let Ok(pos) = me.position() else {
        return (0, 0);
    };

    if st.processed.len() > MAX_CACHE_ENTRIES {
        st.processed.clear();
    }

    let mask = st.slot_mask;
    let keep_acc = st.keep_one_accessory;
    let radius = st.radius();
    let mut checked = 0usize;
    let mut modified = 0usize;

    if st.include_player {
        if let Ok(h) = me.entity().handle() {
            let key = h.0;
            if st.processed.get(&key).copied() != Some(mask) {
                match strip_ped(g, &me, key, mask, keep_acc, &piece_slots, &mut st.originals) {
                    Ok(StripOutcome::Modified) => {
                        modified += 1;
                        st.processed.insert(key, mask);
                    }
                    Ok(StripOutcome::NoMatch) => {
                        st.processed.insert(key, mask);
                    }
                    _ => {}
                }
            }
        }
    }

    for ped in g.peds_near(pos, radius) {
        if checked >= limit {
            break;
        }
        let Ok(handle) = ped.entity().handle() else {
            continue;
        };
        let key = handle.0;
        if st.processed.get(&key).copied() == Some(mask) {
            continue;
        }
        checked += 1;
        match strip_ped(g, &ped, key, mask, keep_acc, &piece_slots, &mut st.originals) {
            Ok(StripOutcome::Modified) => {
                modified += 1;
                st.processed.insert(key, mask);
            }
            Ok(StripOutcome::NoMatch) => {
                st.processed.insert(key, mask);
            }
            // Do NOT cache NotReady or transient errors — retry on next tick!
            _ => {}
        }
    }

    (checked, modified)
}

fn ensure_auto_task(g: &Game<'_>, state: &Rc<RefCell<State>>) {
    let need_task = {
        let st = state.borrow();
        st.auto_strip && st.slot_mask != 0
    };
    let mut st = state.borrow_mut();
    if need_task {
        if st.task.is_none() {
            let state_cl = Rc::clone(state);
            st.task = Some(g.every(TICK_MS, move |g| {
                let mut st = state_cl.borrow_mut();
                if st.auto_strip && st.slot_mask != 0 {
                    st.tick_counter = st.tick_counter.wrapping_add(1);
                    if st.force_cutscene && g.cutscene_active() {
                        st.processed.clear();
                    }
                    if st.tick_counter % RESCAN_TICKS == 0 {
                        st.refresh_catalog_if_changed();
                        st.processed.clear();
                    }
                    let _ = sweep_nearby(g, &mut st, MAX_PEDS_PER_TICK);
                }
                Ok(viper::Flow::Continue)
            }));
        }
    } else if let Some(id) = st.task.take() {
        g.cancel(id);
    }
}

struct UnequipMenu {
    state: Rc<RefCell<State>>,
}

impl UnequipMenu {
    fn build_page(&self) -> Page {
        let st = self.state.borrow();
        Page::new(MAIN, st.title(), st.build_rows())
    }

    fn refresh(&self, menu: &mut Menu) {
        let st = self.state.borrow();
        let rows = st.build_rows();
        drop(st);
        if let Some(page) = menu.page_mut() {
            page.set_rows(rows);
        }
    }
}

impl MenuHandler for UnequipMenu {
    fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
        Ok(self.build_page())
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Toggled {
                page: MAIN,
                row: ROW_AUTO,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.auto_strip = on;
                    st.processed.clear();
                    if on && st.slot_mask != 0 {
                        let _ = sweep_nearby(g, &mut st, MAX_PEDS_PER_TICK);
                    }
                    st.save(g);
                }
                ensure_auto_task(g, &self.state);
                self.refresh(menu);
                let _ = g.notify(if on {
                    "NPC Slot Unequip: Auto-Strip ON"
                } else {
                    "NPC Slot Unequip: Auto-Strip OFF"
                });
            }
            Event::Toggled { page: MAIN, row, on }
                if (ROW_SLOT_BASE..ROW_SLOT_BASE + Slot::ALL.len()).contains(&row) =>
            {
                let slot = Slot::ALL[row - ROW_SLOT_BASE];
                {
                    let mut st = self.state.borrow_mut();
                    st.set_slot(slot, on);
                    st.processed.clear();
                    st.save(g);
                }
                ensure_auto_task(g, &self.state);
                self.refresh(menu);
                let _ = g.notify(&format!(
                    "{}: {}",
                    slot.short(),
                    if on { "WILL UNEQUIP" } else { "keep" }
                ));
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_INCLUDE_PLAYER,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.include_player = on;
                    st.processed.clear();
                    st.save(g);
                }
                self.refresh(menu);
                let _ = g.notify(if on {
                    "Include Player: ON"
                } else {
                    "Include Player: OFF"
                });
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_AUTOLOAD,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.autoload = on;
                    st.save(g);
                }
                self.refresh(menu);
                let _ = g.notify(if on {
                    "NPC Slot Unequip: Auto-Load ON"
                } else {
                    "NPC Slot Unequip: Auto-Load OFF"
                });
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_KEEP_ACCESSORY,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.keep_one_accessory = on;
                    st.processed.clear();
                    st.save(g);
                }
                self.refresh(menu);
                let _ = g.notify(if on {
                    "Keep 1 Tiny Accessory (Anti-Fallback): ON"
                } else {
                    "Keep 1 Tiny Accessory (Anti-Fallback): OFF"
                });
            }
            Event::Toggled {
                page: MAIN,
                row: ROW_FORCE_CUTSCENE,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.force_cutscene = on;
                    st.processed.clear();
                    st.save(g);
                }
                self.refresh(menu);
                let _ = g.notify(if on {
                    "Force Re-Strip in Cutscenes: ON"
                } else {
                    "Force Re-Strip in Cutscenes: OFF"
                });
            }
            Event::Selected {
                page: MAIN,
                row: ROW_APPLY_NOW,
            } => {
                let (checked, modified) = {
                    let mut st = self.state.borrow_mut();
                    st.refresh_catalog_if_changed();
                    st.processed.clear();
                    sweep_nearby(g, &mut st, 128)
                };
                self.refresh(menu);
                let _ = g.notify(&format!(
                    "NPC Slot Unequip: updated {modified} / {checked} nearby peds"
                ));
            }
            Event::Selected {
                page: MAIN,
                row: ROW_REVERT_ALL,
            } => {
                let restored = {
                    let mut st = self.state.borrow_mut();
                    st.auto_strip = false;
                    if let Some(id) = st.task.take() {
                        g.cancel(id);
                    }
                    st.save(g);
                    revert_all(g, &mut st)
                };
                self.refresh(menu);
                let _ = g.notify(&format!(
                    "NPC Slot Unequip: reverted {restored} nearby peds"
                ));
            }
            Event::Selected {
                page: MAIN,
                row: ROW_RADIUS,
            } => {
                let r = {
                    let mut st = self.state.borrow_mut();
                    st.radius_idx = (st.radius_idx + 1) % RADII.len();
                    st.processed.clear();
                    st.save(g);
                    st.radius()
                };
                self.refresh(menu);
                let _ = g.notify(&format!("Scan radius: {r:.0}m"));
            }
            Event::Selected {
                page: MAIN,
                row: ROW_CLEAR,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.auto_strip = false;
                    st.slot_mask = 0;
                    st.processed.clear();
                    st.save(g);
                }
                ensure_auto_task(g, &self.state);
                self.refresh(menu);
                let _ = g.notify("NPC Slot Unequip: cleared all selections");
            }
            _ => {}
        }
        Ok(())
    }
}

fn register(m: &mut Mod) {
    m.author("VIper").description(
        "Mass-unequip selected clothing slots (Head, Face, Hair, Torso, Legs, Underwear, Footwear, Accessories, Other/NPC) across nearby NPCs, with Revert All and Auto-Load.",
    );
    let state = Rc::new(RefCell::new(State::new()));
    let autoload_state = Rc::clone(&state);
    m.on_start(move |g| {
        let st_rc = Rc::clone(&autoload_state);
        g.every(1000, move |g| {
            if g.player().is_err() {
                return Ok(viper::Flow::Continue);
            }
            let resume = st_rc.borrow_mut().load_saved(g);
            if resume {
                ensure_auto_task(g, &st_rc);
                let _ = g.notify("NPC Slot Unequip: auto-loaded saved settings");
            }
            Ok(viper::Flow::Stop)
        });
        Ok(())
    });
    m.menu(Key::F8, UnequipMenu { state });
}
