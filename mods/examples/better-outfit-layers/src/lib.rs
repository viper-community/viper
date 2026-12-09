//! Better Outfit Layers v0.1.1: unlocks free clothing layering in GTA VI (1.0.2.1) — wear
//! jackets over dresses, socks with slippers/sandals, multiple layered tops (shirts + overshirts /
//! hoodies / jackets), hats with masks / hoods / eyewear, and multiple stacked belts, drop leg
//! pouches, holsters, bags, and gear attachments without GTA VI's wardrobe or Appearance Menu
//! conflict resolver stripping your existing pieces.
//!
//! Includes:
//! - **Free Layering Mode** (default On): automatically detects when equipping a new piece strips
//!   a conflicting layer and re-merges the displaced piece cleanly onto your ped.
//! - **Base Layer Pinning**: snapshot your current outfit as a Base Layer, then arm
//!   **Merge Next Equipped Item Onto Base** to combine any newly equipped item directly onto it.
//! - **Browse & Layer Piece**: browse currently loaded clothing pieces by category and layer any
//!   piece directly on top of your current outfit (or toggle worn pieces off).
//! - **Undo Last Layer** (16-step history) and persistent settings/pinned base via `g.store()`.
//!
//! Open the menu via VIper's standardized Mod Menu key (auto-assigned F5–F12 in Key Bindings).

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::appearance::{Item, Outfit, APPLY_TIMEOUT_MS};
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Error, Game, Mod, Model, Result, ScriptHandle, TaskId};
use viper_rt::command::{self as raw, Args};
use viper_rt::engine::{self, rd};
use viper_rt::layout::game as cmd;
use viper_rt::link::game_addr;
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.1.1";

const PAGE_MAIN: u32 = 0;
const PAGE_BROWSE_CATS: u32 = 1;
const PAGE_BROWSE_ITEMS: u32 = 2;

const ROW_FREE_LAYERING: usize = 0;
const ROW_PIN_BASE: usize = 1;
const ROW_MERGE_NEXT: usize = 2;
const ROW_RULE_SOCKS_FOOTWEAR: usize = 3;
const ROW_RULE_OUTERWEAR_DRESS: usize = 4;
const ROW_RULE_MULTI_TOPS: usize = 5;
const ROW_RULE_HATS_FACEWEAR: usize = 6;
const ROW_RULE_GEAR_BELTS: usize = 7;
const ROW_BROWSE_PIECE: usize = 8;
const ROW_UNDO: usize = 9;
const ROW_CLEAR_PIN: usize = 10;
const ROW_NOTIFY: usize = 11;

const CHECK_INTERVAL_MS: u64 = 350;
const COOLDOWN_TICKS: u8 = 5; // ~1.75s grace window after applying a merged outfit
const SET_LOAD_MS: u64 = 12_000;
const FREE_MS: u64 = 2_000;
const MAX_UNDO: usize = 16;

// Full-outfit swap threshold: if at least this many clothing items were both removed and added
// simultaneously in a single tick (e.g. equipping a whole ready-made outfit or story swap), do not
// fight it with Free Layering.
const FULL_SWAP_THRESHOLD: usize = 4;

// =================================================================================================
// Clothing Layer Classification & Pure Layer-Merge Engine
// =================================================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(usize)]
enum LayerKind {
    Outerwear = 0,
    Top = 1,
    Dress = 2,
    Bottom = 3,
    Socks = 4,
    Footwear = 5,
    Hat = 6,
    Facewear = 7,
    Underwear = 8,
    GearBelt = 9,
    Accessory = 10,
}

impl LayerKind {
    const BROWSE_CATS: [LayerKind; 9] = [
        LayerKind::Outerwear,
        LayerKind::Top,
        LayerKind::Dress,
        LayerKind::Socks,
        LayerKind::Footwear,
        LayerKind::Hat,
        LayerKind::Facewear,
        LayerKind::GearBelt,
        LayerKind::Accessory,
    ];

    const fn label(self) -> &'static str {
        match self {
            LayerKind::Outerwear => "Jackets & Outerwear",
            LayerKind::Top => "Tops & Shirts",
            LayerKind::Dress => "Dresses & Full Body",
            LayerKind::Bottom => "Pants & Bottoms",
            LayerKind::Socks => "Socks",
            LayerKind::Footwear => "Footwear & Slippers",
            LayerKind::Hat => "Hats & Headwear",
            LayerKind::Facewear => "Masks & Eyewear",
            LayerKind::Underwear => "Underwear",
            LayerKind::GearBelt => "Gear, Belts & Attachments",
            LayerKind::Accessory => "Jewelry & Accessories",
        }
    }
}

/// Maps a verified GTA VI wardrobe piece `kind` hash to its clothing `LayerKind`.
/// Hair, head, face, skin, body shape, makeup, tattoos, and body armor intentionally return `None`
/// so character identity changes are never treated as clothing layer conflicts.
fn layer_kind_for_hash(kind: u32) -> Option<LayerKind> {
    match kind {
        // Jackets / Outerwear
        0xB82D_0DBA // jackets
        | 0xAC64_1C9A // gilets
        | 0x485E_E834 // vests
        | 0xE06D_30CE // coats
        | 0xD26C_92CC // cape
        => Some(LayerKind::Outerwear),

        // Tops / Shirts / Hoodies / Sweatshirts
        0xB717_4333 // tshirts
        | 0xC2F6_269A // tshirt
        | 0x3F50_F104 // tanktops
        | 0x1B3E_549C // shirts
        | 0x690F_FEE0 // sweatshirts
        | 0x70D4_BE6A // hoodies
        | 0x96B7_9275 // bodice
        | 0x3459_6CE1 // basetops
        | 0x76F0_E272 // aprons
        | 0x5AE6_B7F8 // other clothes group 1
        | 0x8821_AB7C // other clothes group 2
        | 0x9043_C230 // other clothes group 3
        | 0xB0BE_5649 // fitted
        => Some(LayerKind::Top),

        // Dresses / Full Body
        0xE067_789F // dress
        | 0xAC82_AD6B // fullbody
        | 0x9088_52AF // bodysuit
        | 0x596D_BAB8 // costume
        | 0x1FA3_2872 // swimsuit
        => Some(LayerKind::Dress),

        // Bottoms
        0x1D4C_528A // pants
        | 0x9173_11A8 // shorts
        | 0xA0E3_AB7F // skirts
        | 0x4E34_7DC1 // basebottoms
        => Some(LayerKind::Bottom),

        // Socks
        0x7B42_0F92 // socks
        => Some(LayerKind::Socks),

        // Footwear (shoes, slippers, sandals, boots)
        0xD7C6_BADD // shoes
        | 0x777E_C6EF // boots
        => Some(LayerKind::Footwear),

        // Hats / Headwear
        0x9925_C067 // hats
        | 0x119F_1244 // helmets
        | 0xB8F8_D0AE // bandanas
        | 0x50FA_3613 // wigs
        | 0xBCC9_A791 // headphones
        => Some(LayerKind::Hat),

        // Masks / Eyewear / Face wraps
        0x7505_EF42 // masks
        | 0xBF71_8B3A // wraps
        | 0xD49A_5421 // shades
        | 0xAA76_2282 // specs
        | 0x7A4C_DFC3 // goggles
        => Some(LayerKind::Facewear),

        // Underwear
        0x768B_C00A // undies
        | 0xA997_270C // bras
        | 0xB26E_035D // lingerie
        => Some(LayerKind::Underwear),

        // Gear, Belts, Drop Leg Pouches, Holsters, Bags & Tactical Attachments
        0x2BBA_24D3 // beltbuckles (Belts / Buckles)
        | 0xCB93_90D3 // beltattachments (Belts / Attachments — belts, drop leg pouches, utility pouches)
        | 0xE193_801E // holstersleg (Gear / Holsters / Leg)
        | 0x9BD3_32FB // holstersshoulder (Gear / Holsters / Shoulder)
        | 0xBC87_A0F7 // slings (Gear / Slings)
        | 0xE6D5_B700 // gunstraps (Gear / Gun straps)
        | 0xA478_703E // lights (Gear / Lights)
        | 0x2558_4DB6 // camera (Gear / Cameras)
        | 0xA0D2_7180 // backpacks (Bags / Backpacks)
        | 0x9EE0_C21A // loot_bag (Bags / Loot bags)
        | 0x5138_5A91 // loot_parachute (Bags / Parachutes)
        | 0x36F7_8B53 // bagstraps (Bags / Straps)
        | 0x877A_2CF7 // suspenders (Extras / Suspenders)
        | 0x3F7F_3587 // badges (Extras / Badges)
        | 0x5374_A87E // patches (Extras / Patches)
        | 0xF833_735A // pins (Extras / Pins)
        | 0xF964_BFB7 // tags (Extras / Tags)
        | 0xB448_9362 // tapes (Extras / Tapes)
        | 0xA618_C5C9 // medical (Extras / Medical)
        => Some(LayerKind::GearBelt),

        // Jewelry & Accessories
        0xEABE_0032 // gloves
        | 0x7FE8_4E9E // watches
        | 0xE42F_A6F7 // bracelets
        | 0x192E_2C0B // braceletleft
        | 0x284F_1925 // necklaces
        | 0x7939_AA29 // rings
        | 0x1B2A_E76C // piercings
        | 0x8009_30D2 // bodypiercings
        | 0xCC22_98F7 // piercinginvearlobes
        | 0x30A1_9102 // bodychains
        | 0xC612_EE21 // anklets
        | 0x5FC2_9285 // neckwear
        => Some(LayerKind::Accessory),

        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LayerRules {
    free_layering: bool,
    socks_with_footwear: bool,
    outerwear_with_dresses: bool,
    multi_tops: bool,
    hats_with_facewear: bool,
    gear_and_belts: bool,
    notify_on_merge: bool,
}

impl Default for LayerRules {
    fn default() -> Self {
        Self {
            free_layering: true,
            socks_with_footwear: true,
            outerwear_with_dresses: true,
            multi_tops: true,
            hats_with_facewear: true,
            gear_and_belts: true,
            notify_on_merge: true,
        }
    }
}

/// Returns `true` when equipping a piece of kind `added` displaced a piece of kind `removed`
/// and the user's active `LayerRules` say both layers should be kept together.
fn should_preserve_pair(rules: &LayerRules, removed: LayerKind, added: LayerKind) -> bool {
    use LayerKind::*;
    match (removed, added) {
        // Socks + Slippers / Sandals / Shoes / Boots
        (Socks, Footwear) | (Footwear, Socks) => rules.socks_with_footwear,
        // Jackets / Outerwear + Dresses / Full Body
        (Dress, Outerwear) | (Outerwear, Dress) => rules.outerwear_with_dresses,
        // Multi-Tops: Shirt + Overshirt / Hoodie / Jacket / Dress
        (Top, Top) | (Top, Outerwear) | (Outerwear, Top) | (Top, Dress) | (Dress, Top) => {
            rules.multi_tops
        }
        // Hats + Masks / Hoods / Eyewear (also covers hoodies stripping hats or masks)
        (Hat, Facewear)
        | (Facewear, Hat)
        | (Hat, Top)
        | (Facewear, Top)
        | (Hat, Outerwear)
        | (Facewear, Outerwear)
        | (Facewear, Facewear) => rules.hats_with_facewear,
        // Gear, Belts, Drop Leg Pouches, Holsters, Bags & Tactical Attachments:
        // Allow stacking multiple pieces from Belts / Attachments / Gear (e.g. Belt + Drop Leg
        // Pouch + Leg Holster + Backpack) and prevent clothing swaps from stripping worn gear.
        (GearBelt, GearBelt)
        | (GearBelt, Outerwear)
        | (GearBelt, Top)
        | (GearBelt, Dress)
        | (GearBelt, Bottom)
        | (Bottom, GearBelt)
        | (GearBelt, Accessory)
        | (Accessory, GearBelt) => rules.gear_and_belts,
        _ => false,
    }
}

/// Deduplicates `items` by `hash` (preserving the last occurrence so newer variants win)
/// and returns a canonically sorted `Vec<Item>`.
fn normalize_items(items: &[Item]) -> Vec<Item> {
    let mut by_hash: BTreeMap<u32, u32> = BTreeMap::new();
    for &it in items {
        by_hash.insert(it.hash, it.variant);
    }
    by_hash.into_iter().map(|(hash, variant)| Item { hash, variant }).collect()
}

/// Adds `extra` items directly ON TOP of `base` without stripping any existing pieces.
/// If an item with the same `hash` already exists in `base`, its variant is updated to the new one.
fn merge_items_additive(base: &[Item], extra: &[Item]) -> Vec<Item> {
    let mut by_hash: BTreeMap<u32, u32> = BTreeMap::new();
    for &it in base {
        by_hash.insert(it.hash, it.variant);
    }
    for &it in extra {
        by_hash.insert(it.hash, it.variant);
    }
    by_hash.into_iter().map(|(hash, variant)| Item { hash, variant }).collect()
}

/// Removes `hash` from `base`, returning the remaining sorted items.
fn remove_item_hash(base: &[Item], hash: u32) -> Vec<Item> {
    let mut out: Vec<Item> = base.iter().copied().filter(|i| i.hash != hash).collect();
    out.sort_unstable_by_key(|i| (i.hash, i.variant));
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MergeOutcome {
    merged: Vec<Item>,
    preserved_count: usize,
    reason: &'static str,
}

/// Given the player's previous worn items `prev` and current worn items `cur`, computes whether
/// GTA VI's conflict resolver displaced any pieces that should be re-merged under `rules`.
///
/// Returns `None` when:
/// - `rules.free_layering` is `false`
/// - nothing new was added (e.g. the player intentionally removed a piece)
/// - a full outfit swap occurred (`>= FULL_SWAP_THRESHOLD` clothing items both added and removed)
/// - no displaced pieces matched an enabled rule
fn compute_free_layer_merge(
    prev: &[Item],
    cur: &[Item],
    piece_kinds: &BTreeMap<u32, LayerKind>,
    rules: &LayerRules,
) -> Option<MergeOutcome> {
    if !rules.free_layering || prev.is_empty() || cur.is_empty() {
        return None;
    }

    let prev_hashes: BTreeSet<u32> = prev.iter().map(|i| i.hash).collect();
    let cur_hashes: BTreeSet<u32> = cur.iter().map(|i| i.hash).collect();

    let added: Vec<Item> = cur.iter().copied().filter(|i| !prev_hashes.contains(&i.hash)).collect();
    let removed: Vec<Item> = prev.iter().copied().filter(|i| !cur_hashes.contains(&i.hash)).collect();

    if added.is_empty() || removed.is_empty() {
        return None;
    }

    // Do not fight full-outfit swaps (story changes, ready-made outfits).
    let added_clothing = added.iter().filter(|i| piece_kinds.contains_key(&i.hash)).count();
    let removed_clothing = removed.iter().filter(|i| piece_kinds.contains_key(&i.hash)).count();
    if added_clothing >= FULL_SWAP_THRESHOLD && removed_clothing >= FULL_SWAP_THRESHOLD {
        return None;
    }

    let added_kinds: Vec<LayerKind> =
        added.iter().filter_map(|i| piece_kinds.get(&i.hash).copied()).collect();
    if added_kinds.is_empty() {
        return None;
    }

    let mut to_restore: Vec<Item> = Vec::new();
    let mut first_reason: &'static str = "layered piece";
    for rem in removed {
        let Some(&rem_kind) = piece_kinds.get(&rem.hash) else { continue };
        if let Some(&hit_add) =
            added_kinds.iter().find(|&&ak| should_preserve_pair(rules, rem_kind, ak))
        {
            if to_restore.is_empty() {
                first_reason = match (rem_kind, hit_add) {
                    (LayerKind::Socks, LayerKind::Footwear)
                    | (LayerKind::Footwear, LayerKind::Socks) => "Socks + Footwear",
                    (LayerKind::Dress, LayerKind::Outerwear)
                    | (LayerKind::Outerwear, LayerKind::Dress) => "Jacket + Dress",
                    (LayerKind::Top, LayerKind::Top)
                    | (LayerKind::Top, LayerKind::Outerwear)
                    | (LayerKind::Outerwear, LayerKind::Top)
                    | (LayerKind::Top, LayerKind::Dress)
                    | (LayerKind::Dress, LayerKind::Top) => "Multi-Tops",
                    (LayerKind::GearBelt, _) | (_, LayerKind::GearBelt) => "Gear & Belts",
                    _ => "Hat + Mask/Eyewear",
                };
            }
            to_restore.push(rem);
        }
    }

    if to_restore.is_empty() {
        return None;
    }

    let preserved_count = to_restore.len();
    // Keep all current items (with current variants) and add back displaced items.
    let merged = merge_items_additive(&to_restore, cur);
    Some(MergeOutcome { merged, preserved_count, reason: first_reason })
}

/// When "Merge Next Equipped Item Onto Base" is armed and the player equips new item(s) (`cur`
/// differs from `prev` with at least one newly added hash), merges those newly added item(s)
/// directly ON TOP of `pinned_base` without stripping anything from `pinned_base`.
fn compute_pinned_merge(
    pinned_base: &[Item],
    prev: &[Item],
    cur: &[Item],
) -> Option<(Vec<Item>, usize)> {
    if pinned_base.is_empty() || cur.is_empty() {
        return None;
    }
    let prev_hashes: BTreeSet<u32> = prev.iter().map(|i| i.hash).collect();
    let added: Vec<Item> = cur.iter().copied().filter(|i| !prev_hashes.contains(&i.hash)).collect();
    if added.is_empty() {
        return None;
    }
    let merged = merge_items_additive(pinned_base, &added);
    Some((merged, added.len()))
}

// =================================================================================================
// Undo Stack & Persistence Encoding
// =================================================================================================

#[derive(Default)]
struct UndoStack {
    entries: Vec<Vec<Item>>,
}

impl UndoStack {
    fn push(&mut self, items: Vec<Item>) {
        if items.is_empty() {
            return;
        }
        let norm = normalize_items(&items);
        if self.entries.last().is_some_and(|last| last == &norm) {
            return;
        }
        if self.entries.len() >= MAX_UNDO {
            self.entries.remove(0);
        }
        self.entries.push(norm);
    }

    fn pop(&mut self) -> Option<Vec<Item>> {
        self.entries.pop()
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    fn clear(&mut self) {
        self.entries.clear();
    }
}

fn encode_items(items: &[Item]) -> String {
    let mut enc = String::new();
    for (idx, it) in items.iter().enumerate() {
        if idx > 0 {
            enc.push(',');
        }
        enc.push_str(&format!("{:08x}:{}", it.hash, it.variant));
    }
    enc
}

fn decode_items(raw: &str) -> Vec<Item> {
    let mut items = Vec::new();
    for tok in raw.split(',') {
        let mut parts = tok.split(':');
        let Some(h_s) = parts.next() else { continue };
        let Some(v_s) = parts.next() else { continue };
        let Ok(hash) = u32::from_str_radix(h_s.trim(), 16) else { continue };
        let Ok(variant) = v_s.trim().parse::<u32>() else { continue };
        items.push(Item { hash, variant });
    }
    normalize_items(&items)
}

const RULES_V2_BIT: u8 = 1 << 7;

fn encode_rules(r: &LayerRules) -> u8 {
    let mut bits = RULES_V2_BIT;
    if r.free_layering {
        bits |= 1 << 0;
    }
    if r.socks_with_footwear {
        bits |= 1 << 1;
    }
    if r.outerwear_with_dresses {
        bits |= 1 << 2;
    }
    if r.multi_tops {
        bits |= 1 << 3;
    }
    if r.hats_with_facewear {
        bits |= 1 << 4;
    }
    if r.notify_on_merge {
        bits |= 1 << 5;
    }
    if r.gear_and_belts {
        bits |= 1 << 6;
    }
    bits
}

fn decode_rules(bits: u8) -> LayerRules {
    let is_v2 = (bits & RULES_V2_BIT) != 0;
    LayerRules {
        free_layering: (bits & (1 << 0)) != 0,
        socks_with_footwear: (bits & (1 << 1)) != 0,
        outerwear_with_dresses: (bits & (1 << 2)) != 0,
        multi_tops: (bits & (1 << 3)) != 0,
        hats_with_facewear: (bits & (1 << 4)) != 0,
        gear_and_belts: if is_v2 { (bits & (1 << 6)) != 0 } else { true },
        notify_on_merge: (bits & (1 << 5)) != 0,
    }
}

// =================================================================================================
// Verified GTA VI (1.0.2.1) Wardrobe Catalog, Names, NPC Set Streaming & Style Unlock
// =================================================================================================

static NPC_CACHE_BYTES: &[u8] = include_bytes!("../../../appearance_menu/src/npc_cache.bin");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NpcSource {
    model: Model,
    set: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NpcPiece {
    hash: u32,
    source: u16,
    kind: u32,
}

#[derive(Default)]
struct NpcCache {
    sources: Vec<NpcSource>,
    pieces: Vec<NpcPiece>,
}

impl NpcCache {
    fn parse(raw: &[u8]) -> Option<Self> {
        struct Bytes<'a>(&'a [u8]);
        impl<'a> Bytes<'a> {
            fn take(&mut self, n: usize) -> Option<u64> {
                let b = self.0.get(..n)?;
                self.0 = &self.0[n..];
                Some(b.iter().rev().fold(0u64, |v, &x| (v << 8) | u64::from(x)))
            }
            fn u32(&mut self) -> Option<u32> {
                Some(self.take(4)? as u32)
            }
            fn skip(&mut self, n: usize) -> Option<()> {
                self.0 = self.0.get(n..)?;
                Some(())
            }
        }
        let mut b = Bytes(raw.strip_prefix(b"NPC2")?);
        let sources_n = b.u32()? as usize;
        let kinds_n = b.u32()? as usize;
        let styles_n = b.u32()? as usize;
        let looks_n = b.u32()? as usize;
        let pieces_n = b.u32()? as usize;
        let width = b.u32()? as usize;

        let mut sources = Vec::with_capacity(sources_n);
        for _ in 0..sources_n {
            let model = Model::from_hash(b.take(8)?);
            let set = b.u32()?;
            sources.push(NpcSource { model, set });
        }
        let mut kinds = Vec::with_capacity(kinds_n);
        for _ in 0..kinds_n {
            kinds.push(b.u32()?);
        }
        b.skip(styles_n.checked_mul(4)?)?;
        b.skip(looks_n.checked_mul(4)?)?;

        let mut pieces = Vec::with_capacity(pieces_n);
        for _ in 0..pieces_n {
            let hash = b.u32()?;
            let from = b.take(2)? as u16;
            let kind_idx = b.take(2)? as usize;
            let _body = b.take(1)?;
            let nv = b.take(2)? as usize;
            b.skip(nv.checked_mul(width)?)?;
            let nl = b.take(1)? as usize;
            b.skip(nl.checked_mul(2)?)?;
            let kind = *kinds.get(kind_idx)?;
            if (from as usize) < sources.len() {
                pieces.push(NpcPiece { hash, source: from, kind });
            }
        }
        pieces.sort_unstable_by_key(|p| p.hash);
        pieces.dedup_by_key(|p| p.hash);
        Some(Self { sources, pieces })
    }

    fn find(&self, hash: u32) -> Option<NpcPiece> {
        self.pieces.binary_search_by_key(&hash, |p| p.hash).ok().map(|i| self.pieces[i])
    }

    fn source_of(&self, hash: u32) -> Option<(usize, NpcSource)> {
        let p = self.find(hash)?;
        let idx = p.source as usize;
        self.sources.get(idx).copied().map(|s| (idx, s))
    }
}

// Verified wardrobe catalog & names table addresses (identical to Appearance Menu `catalog.rs`).
const NAMES_GLOBAL: u32 = 0x099F_ED10;
const PIECES_GLOBAL: u32 = 0x0AB5_66C0;
const PIECES_SITE: u32 = 0x041A_8CA2;
const PIECES_SITE_BYTES: [u8; 7] = [0x48, 0x8b, 0x0d, 0x67, 0x60, 0x85, 0x05];
const PIECE_SIZE: usize = 0x58;
const PIECE_PARENT: usize = 0x04;
const PIECE_VARIANT_COUNT: usize = 0x0C;
const PIECE_VARIANTS: usize = 0x10;
const PIECE_KIND: usize = 0x18;
const VARIANT_SIZE: usize = 0xB8;
const PROPS_OFF: usize = 0x30;
const PROP_COUNT_OFF: usize = 0x38;
const PROP_DEFAULT: u32 = 0x1C65_C1AA;
const USUAL_VARIANT: u32 = 0x44E2_1C90;
const TEMPLATES: [u32; 2] = [0x8D68_149D, 0xDC0F_0754];

// NPC clothing set streaming (verified sites from Appearance Menu `sets.rs`).
const SET_LIST_OF: (u32, [u8; 16]) = (
    0x00FB_4C70,
    [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x3d, 0xc2, 0x49, 0x8f, 0x06, 0x48, 0x85],
);
const SET_KEY_OF: (u32, [u8; 16]) = (
    0x0075_E940,
    [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xff, 0x44],
);
const SET_REQUEST: (u32, [u8; 16]) = (
    0x007A_0F90,
    [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38],
);

// Story/mission-gated style unlock (verified sites from Appearance Menu `fast.rs`).
const HAS_STYLE: (u32, [u8; 16]) = (
    0x03E4_7940,
    [0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc6, 0x89, 0xcb, 0xe8, 0x60, 0xe6, 0x21, 0xfc],
);
const NEEDS: (u32, [u8; 16]) = (
    0x03E4_9960,
    [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x89, 0xd6, 0x89, 0xca, 0x44, 0x89, 0xc3, 0x44, 0x89],
);
const NEEDED_ID: usize = 8;
const ALLOW: (u32, [u8; 16]) = (
    0x0277_6A40,
    [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x05, 0x8e, 0x2a],
);
const ENTER: (u32, [u8; 16]) = (
    0x0000_4B40,
    [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c, 0x48],
);
const LEAVE: (u32, [u8; 16]) = (
    0x04D9_DAB0,
    [0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a, 0x49, 0xb8, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff],
);

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct SetKey([u32; 4]);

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

    fn text(&mut self, at: usize) -> Option<String> {
        let mut s = String::new();
        for i in 0..96 {
            match self.get::<u8>(at + i)? {
                0 => return (!s.is_empty()).then_some(s),
                c @ 0x20..=0x7e => s.push(c as char),
                _ => return None,
            }
        }
        None
    }
}

fn name_hash(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        let c = match b {
            b'A'..=b'Z' => b + 32,
            b'\\' => b'/',
            c => c,
        };
        h = h.wrapping_add(c as u32).wrapping_mul(0x401);
        h ^= h >> 6;
    }
    h = h.wrapping_mul(9);
    (h ^ (h >> 11)).wrapping_mul(0x8001)
}

fn code_is(rva: u32, want: &[u8; 16]) -> bool {
    SafeMem::default().get::<[u8; 16]>(game_addr(rva)) == Some(*want)
}

fn sets_supported() -> bool {
    [SET_LIST_OF, SET_KEY_OF, SET_REQUEST].iter().all(|(rva, want)| code_is(*rva, want))
}

fn sets_start(s: NpcSource) -> Option<u16> {
    if !sets_supported() {
        return None;
    }
    let id = engine::lookup_model(s.model.hash())?.id;
    let mut key = SetKey::default();
    // SAFETY: first bytes verified; fills 12-byte key in stack buffer.
    let key_fn: extern "C" fn(*mut SetKey, u32, u32) -> usize =
        unsafe { core::mem::transmute(game_addr(SET_KEY_OF.0)) };
    key_fn(&mut key, id, s.set);
    if key.0[0] == 0 {
        return None;
    }
    #[repr(C, align(16))]
    struct Zero([u8; 16]);
    type ReqFn = extern "C" fn(*mut u16, *const u32, *const SetKey, *const u32, u8, u8, u8, *const Zero);
    // SAFETY: first bytes verified; requests model + clothing set.
    let req_fn: ReqFn = unsafe { core::mem::transmute(game_addr(SET_REQUEST.0)) };
    let (mut word, zero, extra) = (0u16, 0u32, Zero([0; 16]));
    req_fn(&mut word, &id, &key, &zero, cmd::model_request::FLAGS_SCRIPT, 1, 1, &extra);
    (word & cmd::model_request::INDEX_MASK != 0).then_some(word)
}

fn sets_ready(word: u16) -> bool {
    engine::model_request_loaded(word)
}

fn sets_stop(word: u16) {
    engine::release_model_request(word);
}

fn allow_supported() -> bool {
    [HAS_STYLE, NEEDS, ALLOW, ENTER, LEAVE].iter().all(|(rva, want)| code_is(*rva, want))
}

fn allow_item(i: Item) {
    // SAFETY: first bytes of all five functions were verified; runs in VIper hook under OUTFIT_LOCK.
    unsafe {
        let has_style: extern "C" fn(u32, u32, u32) -> bool = core::mem::transmute(game_addr(HAS_STYLE.0));
        if !has_style(0, i.hash, i.variant) {
            return;
        }
        let needs: extern "C" fn(u32, u32, u32) -> usize = core::mem::transmute(game_addr(NEEDS.0));
        let allow: extern "C" fn(u64) = core::mem::transmute(game_addr(ALLOW.0));
        let enter: extern "C" fn(usize) = core::mem::transmute(game_addr(ENTER.0));
        let leave: extern "C" fn(usize) = core::mem::transmute(game_addr(LEAVE.0));
        let lock = game_addr(cmd::OUTFIT_LOCK);
        enter(lock);
        let tag = needs(i.hash, i.variant, 0);
        let id = if tag == 0 {
            0
        } else {
            (tag as *const u8).add(NEEDED_ID).cast::<u64>().read_unaligned()
        };
        if id != 0 {
            allow(id);
        }
        leave(lock);
    }
}

fn outfit_request_id(o: Outfit) -> [u64; 2] {
    let mut a = Args::new();
    a.u32(o.handle());
    // SAFETY: (u32 outfit) -> 12-byte request id in two slots.
    let r = unsafe { raw::call(&cmd::OUTFIT_REQUEST_ID, &a, 2) };
    [r.0[0], r.0[1] & 0xFFFF_FFFF]
}

fn outfit_is_loaded(o: Outfit) -> bool {
    let id = outfit_request_id(o);
    let mut a = Args::new();
    a.u64(id[0]).u64(id[1]);
    // SAFETY: (12-byte request id in two slots) -> bool.
    unsafe { raw::call(&cmd::OUTFIT_REQUEST_IS_LOADED, &a, 1) }.bool()
}

fn apply_outfit_request(o: Outfit, ped: ScriptHandle) -> bool {
    let id = outfit_request_id(o);
    let mut a = Args::new();
    a.handle(ped).u64(id[0]).u64(id[1]).bool(false);
    // SAFETY: (Handle ped, 12-byte request id in two slots, bool) -> bool.
    unsafe { raw::call(&cmd::PED_APPLY_OUTFIT_REQUEST, &a, 1) }.bool()
}

fn read_pieces_table(m: &mut SafeMem) -> Option<BTreeMap<u32, usize>> {
    let site = m.get::<[u8; 7]>(game_addr(PIECES_SITE))?;
    if site != PIECES_SITE_BYTES {
        return None;
    }
    let t = m.get::<usize>(game_addr(PIECES_GLOBAL))?;
    if m.get::<u8>(t + 0x28) != Some(1) {
        return None;
    }
    let records = m.get::<usize>(t + 0x10)?;
    let raw_n = m.get::<u32>(t + 0x18)?;
    let groups = m.get::<usize>(t + 0x20)?;
    let n = (raw_n & 0x0FFF_FFFF) as usize;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return None;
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
    Some(recs)
}

fn pieces_listed(hashes: &[u32]) -> bool {
    if hashes.is_empty() {
        return true;
    }
    let mut m = SafeMem::default();
    read_pieces_table(&mut m).is_some_and(|t| hashes.iter().all(|h| t.contains_key(h)))
}

fn resolve_kind(m: &mut SafeMem, recs: &BTreeMap<u32, usize>, rec: usize) -> u32 {
    let mut at = Some(rec);
    for _ in 0..8 {
        let Some(r) = at else { break };
        if let Some(k) = m.get::<u32>(r + PIECE_KIND) {
            if k != 0 {
                return k;
            }
        }
        at = m.get::<u32>(r + PIECE_PARENT).filter(|h| *h != 0).and_then(|h| recs.get(&h).copied());
    }
    0
}

fn resolve_default_variant(m: &mut SafeMem, recs: &BTreeMap<u32, usize>, rec: usize) -> Option<u32> {
    let mut all: Vec<u32> = Vec::new();
    let mut default = None;
    let mut at = Some(rec);
    for _ in 0..8 {
        let Some(r) = at else { break };
        let n = m.get::<u32>(r + PIECE_VARIANT_COUNT).unwrap_or(0) as usize;
        let p = m.get::<usize>(r + PIECE_VARIANTS).unwrap_or(0);
        if n <= 256 && p != 0 {
            for i in 0..n {
                match m.get::<u32>(p + i * VARIANT_SIZE) {
                    Some(v) if v != 0 && !all.contains(&v) => all.push(v),
                    Some(_) => {}
                    None => break,
                }
            }
        }
        let props = m.get::<usize>(r + PROPS_OFF).unwrap_or(0);
        let np = m.get::<u16>(r + PROP_COUNT_OFF).unwrap_or(0) as usize;
        if default.is_none() && np <= 64 && props != 0 {
            for i in 0..np {
                let q = props + i * 24;
                if m.get::<u32>(q) == Some(PROP_DEFAULT) && m.get::<u32>(q + 12).unwrap_or(0) != 0 {
                    default = m.get::<usize>(q + 16).and_then(|v| m.get::<u32>(v));
                }
            }
        }
        at = m.get::<u32>(r + PIECE_PARENT).filter(|h| *h != 0).and_then(|h| recs.get(&h).copied());
    }
    if all.is_empty() {
        return None;
    }
    default
        .filter(|d| all.contains(d))
        .or_else(|| all.contains(&USUAL_VARIANT).then_some(USUAL_VARIANT))
        .or_else(|| all.first().copied())
}

fn read_names_for(m: &mut SafeMem, wanted_hashes: &BTreeSet<u32>) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    if wanted_hashes.is_empty() {
        return out;
    }
    let Some(dict) = m.get::<usize>(game_addr(NAMES_GLOBAL)) else {
        return out;
    };
    let n = (m.get::<u32>(dict + 0x10).unwrap_or(0) & 0x0FFF_FFFF) as usize;
    let groups = m.get::<usize>(dict + 0x18).unwrap_or(0);
    if !n.is_power_of_two() || n > 0x10_0000 || groups == 0 {
        return out;
    }
    for g in 0..n {
        let base = groups + g * 0x110;
        let Some(ctrl) = m.get::<[u8; 16]>(base) else { break };
        for (i, c) in ctrl.iter().enumerate() {
            if *c >= 0x80 {
                continue;
            }
            let slot = base + 0x10 + 16 * i;
            let Some(hash) = m.get::<u32>(slot) else { continue };
            if !wanted_hashes.contains(&hash) || out.contains_key(&hash) {
                continue;
            }
            let Some(p) = m.get::<usize>(slot + 8) else { continue };
            if let Some(s) = m.text(p).filter(|s| name_hash(s) == hash) {
                out.insert(hash, s);
            }
        }
    }
    out
}

fn prettify_piece_name(raw: &str) -> String {
    let s = raw.strip_prefix("GARMENT_").unwrap_or(raw);
    let s = s.strip_prefix("S01_").unwrap_or(s);
    let mut out = String::new();
    for (idx, word) in s.split('_').filter(|w| !w.is_empty()).enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            for c in first.to_uppercase() {
                out.push(c);
            }
            for c in chars {
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    if out.is_empty() {
        String::from(raw)
    } else {
        out
    }
}

#[derive(Clone, Debug)]
struct CatalogPiece {
    hash: u32,
    default_variant: u32,
    label: String,
}

fn load_piece_kinds() -> (BTreeMap<u32, LayerKind>, BTreeSet<u32>) {
    let mut m = SafeMem::default();
    let Some(recs) = read_pieces_table(&mut m) else {
        return (BTreeMap::new(), BTreeSet::new());
    };
    let mut kinds = BTreeMap::new();
    let mut non_clothing = BTreeSet::new();
    for (&hash, &rec) in &recs {
        let k = resolve_kind(&mut m, &recs, rec);
        if let Some(lk) = layer_kind_for_hash(k) {
            kinds.insert(hash, lk);
        } else {
            non_clothing.insert(hash);
        }
    }
    (kinds, non_clothing)
}

fn load_browse_catalog(category: LayerKind) -> Vec<CatalogPiece> {
    let mut m = SafeMem::default();
    let Some(recs) = read_pieces_table(&mut m) else {
        return Vec::new();
    };
    let mut matching: Vec<(u32, u32)> = Vec::new();
    let mut wanted_names = BTreeSet::new();
    for (&hash, &rec) in &recs {
        if TEMPLATES.contains(&hash) {
            continue;
        }
        let k = resolve_kind(&mut m, &recs, rec);
        if layer_kind_for_hash(k) != Some(category) {
            continue;
        }
        let Some(var) = resolve_default_variant(&mut m, &recs, rec) else { continue };
        matching.push((hash, var));
        wanted_names.insert(hash);
    }
    let names = read_names_for(&mut m, &wanted_names);
    let mut items: Vec<CatalogPiece> = Vec::with_capacity(matching.len());
    for (hash, default_variant) in matching {
        let label = match names.get(&hash) {
            Some(raw) if raw.contains("PARACHUTE") || raw.starts_with("GARMENT_PHONE") => continue,
            Some(raw) => prettify_piece_name(raw),
            None => format!("Piece {:08X}", hash),
        };
        items.push(CatalogPiece { hash, default_variant, label });
    }
    items.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.hash.cmp(&b.hash)));
    items
}

// =================================================================================================
// Runtime State & Outfit Application
// =================================================================================================

struct LayerState {
    rules: LayerRules,
    pinned_base: Vec<Item>,
    pinned_model: Option<Model>,
    merge_next_onto_pin: bool,
    last_seen: Vec<Item>,
    last_model: Option<Model>,
    undo: UndoStack,
    piece_kinds: Option<BTreeMap<u32, LayerKind>>,
    known_non_clothing: BTreeSet<u32>,
    npc_cache: Option<NpcCache>,
    held_sets: BTreeMap<usize, u16>,
    browse_category: LayerKind,
    browse_items: Vec<CatalogPiece>,
    applying: bool,
    apply_gen: u64,
    cooldown: u8,
    watcher: Option<TaskId>,
}

impl Default for LayerState {
    fn default() -> Self {
        Self {
            rules: LayerRules::default(),
            pinned_base: Vec::new(),
            pinned_model: None,
            merge_next_onto_pin: false,
            last_seen: Vec::new(),
            last_model: None,
            undo: UndoStack::default(),
            piece_kinds: None,
            known_non_clothing: BTreeSet::new(),
            npc_cache: None,
            held_sets: BTreeMap::new(),
            browse_category: LayerKind::Outerwear,
            browse_items: Vec::new(),
            applying: false,
            apply_gen: 0,
            cooldown: 0,
            watcher: None,
        }
    }
}

impl LayerState {
    fn needs_watcher(&self) -> bool {
        self.rules.free_layering || (self.merge_next_onto_pin && !self.pinned_base.is_empty())
    }

    fn save(&self, g: &Game<'_>) {
        let s = g.store();
        let _ = s.set("layers.rules_bits", i64::from(encode_rules(&self.rules)));
        if let Some(m) = self.pinned_model {
            if !self.pinned_base.is_empty() {
                let _ = s.set("layers.pinned_model", &format!("{:016x}", m.hash()));
                let _ = s.set("layers.pinned_items", &encode_items(&self.pinned_base));
            } else {
                let _ = s.remove("layers.pinned_model");
                let _ = s.remove("layers.pinned_items");
            }
        } else {
            let _ = s.remove("layers.pinned_model");
            let _ = s.remove("layers.pinned_items");
        }
    }

    fn load_saved(&mut self, g: &Game<'_>) {
        let s = g.store();
        if let Some(bits) = s.get_i64("layers.rules_bits") {
            self.rules = decode_rules(bits as u8);
        }
        if let (Some(m_hex), Some(items_str)) =
            (s.get("layers.pinned_model"), s.get("layers.pinned_items"))
        {
            if let Ok(mh) = u64::from_str_radix(m_hex.trim(), 16) {
                let items = decode_items(&items_str);
                if !items.is_empty() {
                    self.pinned_model = Some(Model::from_hash(mh));
                    self.pinned_base = items;
                }
            }
        }
        let pinned = self.pinned_base.clone();
        self.refresh_piece_kinds_for(&pinned);
        viper::log!(
            "better-outfit-layers v{}: loaded settings (free={}, socks={}, dress_jacket={}, multi_tops={}, hats={}, gear_belts={}, pinned={})",
            MOD_VERSION,
            self.rules.free_layering,
            self.rules.socks_with_footwear,
            self.rules.outerwear_with_dresses,
            self.rules.multi_tops,
            self.rules.hats_with_facewear,
            self.rules.gear_and_belts,
            self.pinned_base.len()
        );
    }

    fn ensure_npc_cache(&mut self) {
        if self.npc_cache.is_none() {
            self.npc_cache = Some(NpcCache::parse(NPC_CACHE_BYTES).unwrap_or_default());
        }
    }

    fn ensure_piece_kinds(&mut self) {
        self.ensure_npc_cache();
        if self.piece_kinds.is_none() {
            let (kinds, non_clothing) = load_piece_kinds();
            self.piece_kinds = Some(kinds);
            self.known_non_clothing = non_clothing;
        }
    }

    fn refresh_piece_kinds_for(&mut self, items: &[Item]) {
        self.ensure_piece_kinds();
        let mut need_rescan = false;
        let kinds = self.piece_kinds.as_mut().expect("ensure_piece_kinds initialized");
        for item in items {
            if kinds.contains_key(&item.hash) || self.known_non_clothing.contains(&item.hash) {
                continue;
            }
            if let Some(npc_piece) = self.npc_cache.as_ref().and_then(|c| c.find(item.hash)) {
                if let Some(lk) = layer_kind_for_hash(npc_piece.kind) {
                    kinds.insert(item.hash, lk);
                } else {
                    self.known_non_clothing.insert(item.hash);
                }
            } else {
                need_rescan = true;
            }
        }
        if need_rescan {
            let (fresh_kinds, fresh_non) = load_piece_kinds();
            let kinds = self.piece_kinds.as_mut().expect("ensure_piece_kinds initialized");
            for (h, lk) in fresh_kinds {
                kinds.insert(h, lk);
            }
            for h in fresh_non {
                if !kinds.contains_key(&h) {
                    self.known_non_clothing.insert(h);
                }
            }
        }
    }

    fn hold_npc_sets_for(&mut self, items: &[Item]) -> (Vec<u16>, Vec<u32>) {
        self.ensure_npc_cache();
        let mut sources: BTreeMap<usize, NpcSource> = BTreeMap::new();
        let mut npc_hashes = Vec::new();
        if let Some(cache) = self.npc_cache.as_ref() {
            for item in items {
                if let Some((idx, src)) = cache.source_of(item.hash) {
                    sources.insert(idx, src);
                    npc_hashes.push(item.hash);
                }
            }
        }
        let mut wait = Vec::new();
        for (idx, src) in sources {
            if !self.held_sets.contains_key(&idx) {
                if let Some(word) = sets_start(src) {
                    self.held_sets.insert(idx, word);
                } else {
                    continue;
                }
            }
            if let Some(&word) = self.held_sets.get(&idx) {
                if !sets_ready(word) {
                    wait.push(word);
                }
            }
        }
        npc_hashes.sort_unstable();
        npc_hashes.dedup();
        (wait, npc_hashes)
    }

    fn release_unused_sets(&mut self) {
        let mut keep: BTreeSet<usize> = BTreeSet::new();
        if let Some(cache) = self.npc_cache.as_ref() {
            for item in self.pinned_base.iter().chain(self.last_seen.iter()) {
                if let Some((idx, _)) = cache.source_of(item.hash) {
                    keep.insert(idx);
                }
            }
        }
        self.held_sets.retain(|idx, word| {
            let kept = keep.contains(idx);
            if !kept {
                sets_stop(*word);
            }
            kept
        });
    }

    fn release_all_sets(&mut self) {
        for (_, word) in core::mem::take(&mut self.held_sets) {
            sets_stop(word);
        }
    }
}

fn capture_player_outfit(g: &Game<'_>) -> Result<(Model, Vec<Item>)> {
    let me = g.player()?;
    let model = me.model()?;
    let o = Outfit::of(g, &me)?;
    let items = normalize_items(&o.items(g));
    o.release(g);
    if items.is_empty() {
        return Err(Error::Refused("current outfit has no items"));
    }
    Ok((model, items))
}

fn finish_apply(
    g: &Game<'_>,
    state: &Rc<RefCell<LayerState>>,
    gen: u64,
    applied_items: Vec<Item>,
    announce: Option<String>,
    res: Result<()>,
) {
    let mut st = state.borrow_mut();
    if st.apply_gen != gen {
        return;
    }
    st.applying = false;
    st.cooldown = COOLDOWN_TICKS;
    match res {
        Ok(()) => {
            st.last_seen = applied_items;
            if let Some(msg) = announce {
                let _ = g.notify(&msg);
            }
        }
        Err(e) => {
            viper::log!("better-outfit-layers: apply failed: {e:?}");
        }
    }
}

fn stream_and_apply_items(
    g: &Game<'_>,
    state: Rc<RefCell<LayerState>>,
    gen: u64,
    items: Vec<Item>,
    announce: Option<String>,
) -> Result<()> {
    let me = g.player()?;
    let ped_handle = me.entity().handle()?;
    if allow_supported() {
        for &item in &items {
            allow_item(item);
        }
    }
    let outfit = Outfit::new(g)?;
    let mut accepted_items: Vec<Item> = Vec::with_capacity(items.len());
    for &item in &items {
        if outfit.add(g, item).is_ok() {
            accepted_items.push(item);
        } else {
            viper::log!(
                "better-outfit-layers: refused piece {:08X} variant {:08X}",
                item.hash,
                item.variant
            );
        }
    }
    // SAFETY: inside VIper's hook, with an outfit handle we own.
    if accepted_items.is_empty() || !unsafe { engine::outfit_request(outfit.handle()) } {
        outfit.release(g);
        let err = Error::Refused("the game won't stream the layered outfit");
        finish_apply(g, &state, gen, Vec::new(), None, Err(err));
        return Err(err);
    }

    let state_done = Rc::clone(&state);
    g.when(
        APPLY_TIMEOUT_MS,
        move |_| outfit_is_loaded(outfit),
        move |g, loaded| {
            if state_done.borrow().apply_gen != gen {
                outfit.release(g);
                return Ok(());
            }
            if !loaded {
                outfit.release(g);
                finish_apply(
                    g,
                    &state_done,
                    gen,
                    Vec::new(),
                    None,
                    Err(Error::Refused("layered outfit timed out streaming")),
                );
                return Ok(());
            }
            let applied =
                g.ped_from_handle(ped_handle).is_some() && apply_outfit_request(outfit, ped_handle);
            let state_free = Rc::clone(&state_done);
            g.after(FREE_MS, move |g| {
                outfit.release(g);
                if let Ok(mut st) = state_free.try_borrow_mut() {
                    st.release_unused_sets();
                }
                Ok(())
            });
            let res = if applied { Ok(()) } else { Err(Error::EntityGone) };
            finish_apply(g, &state_done, gen, accepted_items, announce, res);
            Ok(())
        },
    );
    Ok(())
}

fn apply_items(
    g: &Game<'_>,
    state: Rc<RefCell<LayerState>>,
    items: Vec<Item>,
    announce: Option<String>,
) -> Result<()> {
    let items = normalize_items(&items);
    if items.is_empty() {
        return Err(Error::InvalidArgument("outfit is empty"));
    }
    let (gen, wait, npc_hashes) = {
        let mut st = state.borrow_mut();
        if st.applying {
            return Ok(());
        }
        st.applying = true;
        st.apply_gen = st.apply_gen.wrapping_add(1);
        let gen = st.apply_gen;
        let (wait, npc_hashes) = st.hold_npc_sets_for(&items);
        (gen, wait, npc_hashes)
    };

    if wait.is_empty() && pieces_listed(&npc_hashes) {
        return stream_and_apply_items(g, state, gen, items, announce);
    }

    let state_wait = Rc::clone(&state);
    let all_ready = move |_: &Game<'_>| wait.iter().all(|w| sets_ready(*w)) && pieces_listed(&npc_hashes);
    g.when(SET_LOAD_MS, all_ready, move |g, _| {
        if state_wait.borrow().apply_gen != gen {
            return Ok(());
        }
        let _ = stream_and_apply_items(g, state_wait, gen, items, announce);
        Ok(())
    });
    Ok(())
}

// =================================================================================================
// Live Layer Watcher
// =================================================================================================

fn watch_tick(g: &Game<'_>, state: &Rc<RefCell<LayerState>>) {
    {
        let mut st = state.borrow_mut();
        if !st.needs_watcher() || st.applying {
            return;
        }
        if st.cooldown > 0 {
            st.cooldown -= 1;
            return;
        }
    }

    if g.cutscene_active() {
        return;
    }

    let Ok(me) = g.player() else { return };
    if !me.is_alive() {
        return;
    }
    let Ok((model, cur_items)) = capture_player_outfit(g) else { return };

    // Determine if we need to perform a pinned-base merge or free-layering conflict recovery.
    let action: Option<(Vec<Item>, Option<String>, bool)> = {
        let mut st = state.borrow_mut();
        st.refresh_piece_kinds_for(&cur_items);

        // First observation or character swap -> record baseline and return.
        if st.last_model != Some(model) || st.last_seen.is_empty() {
            st.last_model = Some(model);
            st.last_seen = cur_items;
            return;
        }

        if cur_items == st.last_seen {
            return;
        }

        let prev = st.last_seen.clone();
        st.refresh_piece_kinds_for(&prev);

        // Priority 1: Armed "Merge Next Equipped Item Onto Base"
        if st.merge_next_onto_pin && st.pinned_model == Some(model) && !st.pinned_base.is_empty() {
            if let Some((merged, added_n)) = compute_pinned_merge(&st.pinned_base, &prev, &cur_items) {
                st.undo.push(prev);
                st.pinned_base = merged.clone();
                st.merge_next_onto_pin = false;
                st.save(g);
                let msg = st.rules.notify_on_merge.then(|| {
                    format!("Better Layers: merged +{added_n} item(s) onto pinned base")
                });
                Some((merged, msg, true))
            } else {
                st.last_seen = cur_items;
                None
            }
        } else if st.rules.free_layering {
            // Priority 2: Automatic Free Layering Mode
            let kinds = st.piece_kinds.as_ref().expect("refresh_piece_kinds_for initialized");
            if let Some(outcome) = compute_free_layer_merge(&prev, &cur_items, kinds, &st.rules) {
                st.undo.push(prev);
                let msg = st.rules.notify_on_merge.then(|| {
                    format!(
                        "Better Layers: kept {} ({} layer{})",
                        outcome.reason,
                        outcome.preserved_count,
                        if outcome.preserved_count == 1 { "" } else { "s" }
                    )
                });
                Some((outcome.merged, msg, false))
            } else {
                st.last_seen = cur_items;
                None
            }
        } else {
            st.last_seen = cur_items;
            None
        }
    };

    if let Some((merged, msg, _disarmed_pin)) = action {
        viper::log!("better-outfit-layers: applying merged outfit ({} items)", merged.len());
        let _ = apply_items(g, Rc::clone(state), merged, msg);
    }
}

fn ensure_watcher(g: &Game<'_>, state: &Rc<RefCell<LayerState>>) {
    let mut st = state.borrow_mut();
    if st.needs_watcher() {
        if st.watcher.is_none() {
            let shared = Rc::clone(state);
            st.watcher = Some(g.every(CHECK_INTERVAL_MS, move |g| {
                watch_tick(g, &shared);
                Ok(viper::Flow::Continue)
            }));
        }
    } else if let Some(id) = st.watcher.take() {
        g.cancel(id);
    }
}

// =================================================================================================
// In-Game Mod Menu (`Better Outfit Layers v0.1.1`)
// =================================================================================================

struct BetterLayersMenu {
    state: Rc<RefCell<LayerState>>,
}

impl BetterLayersMenu {
    fn build_main_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let pin_label = if st.pinned_base.is_empty() {
            String::from("Pin Current Outfit as Base Layer")
        } else {
            format!("Pin Current Outfit as Base Layer ({} pinned)", st.pinned_base.len())
        };
        let undo_label = if st.undo.len() == 0 {
            String::from("Undo Last Layer")
        } else {
            format!("Undo Last Layer ({} saved)", st.undo.len())
        };

        alloc::vec![
            Row::toggle("Free Layering Mode", st.rules.free_layering)
                .description("Automatically preserves displaced layers when GTA VI strips a conflicting piece."),
            Row::action(&pin_label)
                .description("Snapshot your current outfit (e.g. Dress or Socks) as your Base Layer."),
            Row::toggle("Merge Next Equipped Item Onto Base", st.merge_next_onto_pin)
                .description("Arm this, then equip any Jacket/Slippers/Shirt in wardrobe or Appearance Menu to merge both."),
            Row::toggle("Allow Socks + Slippers / Sandals", st.rules.socks_with_footwear)
                .description("Keep Socks on when putting on Slippers, Sandals, Shoes, or Boots (and vice versa)."),
            Row::toggle("Allow Jackets / Outerwear + Dresses", st.rules.outerwear_with_dresses)
                .description("Wear Jackets, Coats, Vests, and Gilets over Dresses and full-body outfits."),
            Row::toggle("Allow Multi-Tops (Shirt + Overshirt/Jacket)", st.rules.multi_tops)
                .description("Layer multiple Shirts, T-Shirts, Hoodies, and Overshirts without stripping the first top."),
            Row::toggle("Allow Hats + Masks / Hoods / Eyewear", st.rules.hats_with_facewear)
                .description("Wear Hats and Helmets together with Masks, Face Wraps, Hoods, and Sunglasses."),
            Row::toggle("Allow Multi-Gear, Belts & Attachments", st.rules.gear_and_belts)
                .description("Stack multiple Belts, Drop Leg Pouches, Holsters, Bags, and Gear Attachments together without replacing the previous piece."),
            Row::submenu("Browse & Layer Piece")
                .description("Add any loaded Jacket, Top, Dress, Socks, Footwear, Hat, Gear/Belt, or Accessory directly on top of your outfit."),
            Row::action(&undo_label)
                .description("Revert to the outfit from before the last layer merge or addition."),
            Row::action("Clear Pinned Layers")
                .description("Clears your pinned Base Layer snapshot and disarms Merge Next."),
            Row::toggle("HUD Notifications", st.rules.notify_on_merge)
                .description("Show a brief notification when layers are merged or preserved."),
        ]
    }

    fn build_browse_cat_rows(&self) -> Vec<Row> {
        LayerKind::BROWSE_CATS
            .iter()
            .map(|cat| {
                Row::submenu(cat.label())
                    .description("Select any piece to layer it ON TOP of your current outfit without stripping existing pieces.")
            })
            .collect()
    }

    fn build_browse_item_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let worn: BTreeSet<u32> = capture_player_outfit(g)
            .map(|(_, items)| items.into_iter().map(|i| i.hash).collect())
            .unwrap_or_default();
        let st = self.state.borrow();
        if st.browse_items.is_empty() {
            return alloc::vec![Row::action("(No loaded pieces in this category yet)")
                .description("Open a wardrobe or Appearance Menu first to stream additional pieces into memory.")];
        }
        st.browse_items
            .iter()
            .map(|p| {
                let is_worn = worn.contains(&p.hash);
                let title = if is_worn {
                    format!("[Worn] {}", p.label)
                } else {
                    p.label.clone()
                };
                Row::action(&title).description(if is_worn {
                    "Currently worn — select to remove this layer."
                } else {
                    "Select to layer directly ON TOP of your current outfit."
                })
            })
            .collect()
    }

    fn refresh_main(&self, menu: &mut Menu) {
        if let Some(p) = menu.page_mut() {
            if p.id == PAGE_MAIN {
                p.set_rows(self.build_main_rows());
            }
        }
    }
}

impl MenuHandler for BetterLayersMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        if let Ok((model, items)) = capture_player_outfit(g) {
            let mut st = self.state.borrow_mut();
            st.refresh_piece_kinds_for(&items);
            if st.last_seen.is_empty() || st.last_model != Some(model) {
                st.last_model = Some(model);
                st.last_seen = items;
            }
        }
        Ok(Page::new(
            PAGE_MAIN,
            format!("Better Outfit Layers v{MOD_VERSION}"),
            self.build_main_rows(),
        ))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, e: Event) -> Result<()> {
        match e {
            Event::Toggled { page: PAGE_MAIN, row: ROW_FREE_LAYERING, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.free_layering = on;
                    st.save(g);
                }
                ensure_watcher(g, &self.state);
                let _ = g.notify(if on {
                    "Free Layering Mode: ON"
                } else {
                    "Free Layering Mode: OFF"
                });
                self.refresh_main(menu);
            }
            Event::Selected { page: PAGE_MAIN, row: ROW_PIN_BASE } => {
                let (model, items) = capture_player_outfit(g)?;
                let count = items.len();
                {
                    let mut st = self.state.borrow_mut();
                    st.refresh_piece_kinds_for(&items);
                    st.pinned_model = Some(model);
                    st.pinned_base = items.clone();
                    st.last_model = Some(model);
                    st.last_seen = items;
                    st.save(g);
                }
                let _ = g.notify(&format!("Pinned Base Layer ({count} items)"));
                self.refresh_main(menu);
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_MERGE_NEXT, on } => {
                if on {
                    let has_pin = !self.state.borrow().pinned_base.is_empty();
                    if !has_pin {
                        // Auto-pin current outfit so the user can do it in one click!
                        let (model, items) = capture_player_outfit(g)?;
                        let mut st = self.state.borrow_mut();
                        st.refresh_piece_kinds_for(&items);
                        st.pinned_model = Some(model);
                        st.pinned_base = items.clone();
                        st.last_model = Some(model);
                        st.last_seen = items;
                        st.merge_next_onto_pin = true;
                        st.save(g);
                    } else {
                        let mut st = self.state.borrow_mut();
                        st.merge_next_onto_pin = true;
                    }
                    ensure_watcher(g, &self.state);
                    let _ = g.notify("Merge Next Armed: equip any piece to merge onto Base Layer");
                } else {
                    self.state.borrow_mut().merge_next_onto_pin = false;
                    ensure_watcher(g, &self.state);
                    let _ = g.notify("Merge Next Onto Base: OFF");
                }
                self.refresh_main(menu);
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_RULE_SOCKS_FOOTWEAR, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.socks_with_footwear = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Socks + Slippers / Footwear: ON"
                } else {
                    "Socks + Slippers / Footwear: OFF"
                });
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_RULE_OUTERWEAR_DRESS, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.outerwear_with_dresses = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Jackets / Outerwear + Dresses: ON"
                } else {
                    "Jackets / Outerwear + Dresses: OFF"
                });
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_RULE_MULTI_TOPS, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.multi_tops = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Multi-Tops (Shirt + Overshirt): ON"
                } else {
                    "Multi-Tops (Shirt + Overshirt): OFF"
                });
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_RULE_HATS_FACEWEAR, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.hats_with_facewear = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Hats + Masks / Eyewear: ON"
                } else {
                    "Hats + Masks / Eyewear: OFF"
                });
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_RULE_GEAR_BELTS, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.gear_and_belts = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "Multi-Gear, Belts & Attachments: ON"
                } else {
                    "Multi-Gear, Belts & Attachments: OFF"
                });
            }
            Event::Selected { page: PAGE_MAIN, row: ROW_BROWSE_PIECE } => {
                menu.push(Page::new(
                    PAGE_BROWSE_CATS,
                    "Browse & Layer Piece",
                    self.build_browse_cat_rows(),
                ));
            }
            Event::Selected { page: PAGE_BROWSE_CATS, row } => {
                if let Some(&cat) = LayerKind::BROWSE_CATS.get(row) {
                    let catalog = load_browse_catalog(cat);
                    {
                        let mut st = self.state.borrow_mut();
                        st.browse_category = cat;
                        st.browse_items = catalog;
                    }
                    menu.push(Page::new(
                        PAGE_BROWSE_ITEMS,
                        cat.label(),
                        self.build_browse_item_rows(g),
                    ));
                }
            }
            Event::Selected { page: PAGE_BROWSE_ITEMS, row } => {
                let picked = self.state.borrow().browse_items.get(row).cloned();
                if let Some(piece) = picked {
                    let (_, cur_items) = capture_player_outfit(g)?;
                    let already_worn = cur_items.iter().any(|i| i.hash == piece.hash);
                    let (next_items, msg) = if already_worn {
                        (
                            remove_item_hash(&cur_items, piece.hash),
                            format!("Removed layer: {}", piece.label),
                        )
                    } else {
                        (
                            merge_items_additive(
                                &cur_items,
                                &[Item { hash: piece.hash, variant: piece.default_variant }],
                            ),
                            format!("Layered on top: {}", piece.label),
                        )
                    };
                    self.state.borrow_mut().undo.push(cur_items);
                    apply_items(g, Rc::clone(&self.state), next_items, Some(msg))?;
                    if let Some(p) = menu.page_mut() {
                        if p.id == PAGE_BROWSE_ITEMS {
                            p.set_rows(self.build_browse_item_rows(g));
                        }
                    }
                }
            }
            Event::Selected { page: PAGE_MAIN, row: ROW_UNDO } => {
                let prev = self.state.borrow_mut().undo.pop();
                if let Some(items) = prev {
                    apply_items(
                        g,
                        Rc::clone(&self.state),
                        items,
                        Some(String::from("Better Layers: undid last layer")),
                    )?;
                    self.refresh_main(menu);
                } else {
                    let _ = g.notify("No previous layer to undo");
                }
            }
            Event::Selected { page: PAGE_MAIN, row: ROW_CLEAR_PIN } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.pinned_base.clear();
                    st.pinned_model = None;
                    st.merge_next_onto_pin = false;
                    st.release_unused_sets();
                    st.save(g);
                }
                ensure_watcher(g, &self.state);
                let _ = g.notify("Cleared Pinned Base Layer");
                self.refresh_main(menu);
            }
            Event::Toggled { page: PAGE_MAIN, row: ROW_NOTIFY, on } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.rules.notify_on_merge = on;
                    st.save(g);
                }
                let _ = g.notify(if on {
                    "HUD Notifications: ON"
                } else {
                    "HUD Notifications: OFF"
                });
            }
            _ => {}
        }
        Ok(())
    }
}

// =================================================================================================
// Registration
// =================================================================================================

fn register(m: &mut Mod) {
    m.author("VIper").description(
        "Unlocks free clothing layering in GTA VI: wear jackets over dresses, socks with slippers/sandals, multi-tops, hats with masks/eyewear, and stacked belts, drop leg pouches, holsters & gear attachments, plus Base Layer pinning, piece browser, and undo.",
    );

    let state = Rc::new(RefCell::new(LayerState::default()));

    let start_state = Rc::clone(&state);
    m.on_start(move |g| {
        let st_rc = Rc::clone(&start_state);
        g.every(1000, move |g| {
            if g.player().is_err() {
                return Ok(viper::Flow::Continue);
            }
            st_rc.borrow_mut().load_saved(g);
            if let Ok((model, items)) = capture_player_outfit(g) {
                let mut st = st_rc.borrow_mut();
                st.refresh_piece_kinds_for(&items);
                st.last_model = Some(model);
                st.last_seen = items;
            }
            ensure_watcher(g, &st_rc);
            Ok(viper::Flow::Stop)
        });
        Ok(())
    });

    let unload_state = Rc::clone(&state);
    m.on_unload(move |g| {
        let mut st = unload_state.borrow_mut();
        if let Some(id) = st.watcher.take() {
            g.cancel(id);
        }
        st.release_all_sets();
        Ok(())
    });

    m.mod_menu(BetterLayersMenu { state });
}

// =================================================================================================
// Host Unit Tests
// =================================================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn item(hash: u32, variant: u32) -> Item {
        Item { hash, variant }
    }

    fn sample_piece_kinds() -> BTreeMap<u32, LayerKind> {
        let entries: &[(u32, u32)] = &[
            (0x1001, 0xE067_789F), // dress -> Dress
            (0x1002, 0xB82D_0DBA), // jacket -> Outerwear
            (0x1003, 0xE06D_30CE), // coat -> Outerwear
            (0x2001, 0x7B42_0F92), // socks -> Socks
            (0x2002, 0xD7C6_BADD), // slippers/shoes -> Footwear
            (0x2003, 0x777E_C6EF), // boots -> Footwear
            (0x3001, 0xB717_4333), // tshirt -> Top
            (0x3002, 0x1B3E_549C), // overshirt -> Top
            (0x3003, 0x70D4_BE6A), // hoodie -> Top
            (0x4001, 0x9925_C067), // hat -> Hat
            (0x4002, 0x7505_EF42), // mask -> Facewear
            (0x4003, 0xD49A_5421), // shades -> Facewear
            (0x5001, 0x1D4C_528A), // pants -> Bottom
            (0x5002, 0x9173_11A8), // shorts -> Bottom
            (0x6001, 0x284F_1925), // necklace -> Accessory
            (0x7001, 0xCB93_90D3), // belt (beltattachments) -> GearBelt
            (0x7002, 0xCB93_90D3), // drop leg pouch (beltattachments) -> GearBelt
            (0x7003, 0x2BBA_24D3), // belt buckle (beltbuckles) -> GearBelt
            (0x7004, 0xE193_801E), // leg holster (holstersleg) -> GearBelt
            (0x7005, 0x9BD3_32FB), // shoulder holster (holstersshoulder) -> GearBelt
            (0x7006, 0xA0D2_7180), // backpack (backpacks) -> GearBelt
        ];
        let mut map = BTreeMap::new();
        for &(h, kind_hash) in entries {
            if let Some(lk) = layer_kind_for_hash(kind_hash) {
                map.insert(h, lk);
            }
        }
        map
    }

    #[test]
    fn dress_plus_jacket_preserves_dress() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        // Player wears Dress (0x1001) + Hair (0x9001, non-clothing).
        let prev = vec![item(0x1001, 1), item(0x9001, 0)];
        // Player equips Jacket (0x1002), and GTA VI strips Dress (0x1001).
        let cur = vec![item(0x1002, 2), item(0x9001, 0)];

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve displaced dress");
        assert_eq!(outcome.preserved_count, 1);
        assert_eq!(outcome.reason, "Jacket + Dress");
        assert_eq!(
            outcome.merged,
            vec![item(0x1001, 1), item(0x1002, 2), item(0x9001, 0)]
        );
    }

    #[test]
    fn socks_plus_slippers_preserves_socks_and_respects_toggle() {
        let kinds = sample_piece_kinds();
        let mut rules = LayerRules::default();
        let prev = vec![item(0x2001, 1), item(0x5001, 1)]; // Socks + Pants
        let cur = vec![item(0x2002, 3), item(0x5001, 1)]; // Slippers stripped Socks

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve socks under slippers");
        assert_eq!(outcome.preserved_count, 1);
        assert_eq!(outcome.reason, "Socks + Footwear");
        assert_eq!(
            outcome.merged,
            vec![item(0x2001, 1), item(0x2002, 3), item(0x5001, 1)]
        );

        // Turning off socks_with_footwear disables this preservation.
        rules.socks_with_footwear = false;
        assert!(compute_free_layer_merge(&prev, &cur, &kinds, &rules).is_none());
    }

    #[test]
    fn multi_tops_shirt_plus_overshirt() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        let prev = vec![item(0x3001, 1), item(0x5001, 1)]; // T-shirt + Pants
        let cur = vec![item(0x3002, 4), item(0x5001, 1)]; // Overshirt stripped T-shirt

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve first top");
        assert_eq!(outcome.preserved_count, 1);
        assert_eq!(outcome.reason, "Multi-Tops");
        assert_eq!(
            outcome.merged,
            vec![item(0x3001, 1), item(0x3002, 4), item(0x5001, 1)]
        );
    }

    #[test]
    fn hat_plus_mask_and_hoodie_preserves_hat() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        let prev = vec![item(0x4001, 1), item(0x3001, 1)]; // Hat + T-shirt
        let cur = vec![item(0x4002, 2), item(0x3001, 1)]; // Mask stripped Hat

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve hat with mask");
        assert_eq!(outcome.preserved_count, 1);
        assert_eq!(outcome.reason, "Hat + Mask/Eyewear");
        assert_eq!(
            outcome.merged,
            vec![item(0x3001, 1), item(0x4001, 1), item(0x4002, 2)]
        );
    }

    #[test]
    fn deliberate_removal_does_not_readd_piece() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        let prev = vec![item(0x1001, 1), item(0x1002, 2)];
        // Player explicitly takes off Jacket (0x1002) without equipping anything new.
        let cur = vec![item(0x1001, 1)];
        assert!(compute_free_layer_merge(&prev, &cur, &kinds, &rules).is_none());
    }

    #[test]
    fn full_outfit_swap_is_not_blocked() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        let prev = vec![
            item(0x1001, 1),
            item(0x2001, 1),
            item(0x3001, 1),
            item(0x4001, 1),
        ];
        let cur = vec![
            item(0x1002, 2),
            item(0x2002, 2),
            item(0x3002, 2),
            item(0x4002, 2),
        ];
        assert!(compute_free_layer_merge(&prev, &cur, &kinds, &rules).is_none());
    }

    #[test]
    fn pinned_base_merge_and_deduplication() {
        let pinned = vec![item(0x1001, 1), item(0x2001, 1), item(0x9001, 0)];
        let prev = pinned.clone();
        // Player equips Jacket (0x1002) and updates Dress variant to 9; GTA VI stripped Socks.
        let cur = vec![item(0x1001, 9), item(0x1002, 3), item(0x9001, 0)];

        let (merged, added_n) =
            compute_pinned_merge(&pinned, &prev, &cur).expect("should merge new jacket onto pin");
        assert_eq!(added_n, 1);
        // Dress, Jacket, Socks, Hair all present with no duplicates.
        assert_eq!(
            merged,
            vec![item(0x1001, 1), item(0x1002, 3), item(0x2001, 1), item(0x9001, 0)]
        );

        // Additive merge deduplicates by hash and lets newer variant win.
        let dedup = merge_items_additive(&[item(0x1001, 1), item(0x2001, 1)], &[item(0x1001, 5)]);
        assert_eq!(dedup, vec![item(0x1001, 5), item(0x2001, 1)]);
    }

    #[test]
    fn undo_stack_deduplicates_and_caps_at_max() {
        let mut stack = UndoStack::default();
        stack.push(vec![item(0x1001, 1)]);
        stack.push(vec![item(0x1001, 1)]); // consecutive duplicate ignored
        assert_eq!(stack.len(), 1);

        for i in 2..=(MAX_UNDO as u32 + 5) {
            stack.push(vec![item(0x1000 + i, 1)]);
        }
        assert_eq!(stack.len(), MAX_UNDO);
        let top = stack.pop().unwrap();
        assert_eq!(top, vec![item(0x1000 + MAX_UNDO as u32 + 5, 1)]);
        stack.clear();
        assert_eq!(stack.len(), 0);
    }

    #[test]
    fn persistence_roundtrip_items_and_rules() {
        let items = vec![item(0xDEAD_BEEF, 42), item(0x0000_1234, 7)];
        let encoded = encode_items(&items);
        let decoded = decode_items(&encoded);
        assert_eq!(decoded, normalize_items(&items));

        let custom = LayerRules {
            free_layering: true,
            socks_with_footwear: false,
            outerwear_with_dresses: true,
            multi_tops: false,
            hats_with_facewear: true,
            gear_and_belts: false,
            notify_on_merge: false,
        };
        assert_eq!(decode_rules(encode_rules(&custom)), custom);
        assert_eq!(decode_rules(encode_rules(&LayerRules::default())), LayerRules::default());

        // Legacy v0.1.0 bitmask (bit 7 unset) upgrades with gear_and_belts enabled by default.
        let legacy_v1_bits: u8 = 0b0011_1111;
        let upgraded = decode_rules(legacy_v1_bits);
        assert!(upgraded.free_layering);
        assert!(upgraded.gear_and_belts);
    }

    #[test]
    fn belt_plus_drop_leg_pouch_stacks_both_pieces() {
        let kinds = sample_piece_kinds();
        let mut rules = LayerRules::default();
        // Player wears Pants (0x5001) + Belt (0x7001, kind beltattachments).
        let prev = vec![item(0x5001, 1), item(0x7001, 2)];
        // Player equips Drop Leg Pouch (0x7002, also kind beltattachments); Appearance Menu / game strips Belt.
        let cur = vec![item(0x5001, 1), item(0x7002, 4)];

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve belt when equipping drop leg pouch");
        assert_eq!(outcome.preserved_count, 1);
        assert_eq!(outcome.reason, "Gear & Belts");
        assert_eq!(
            outcome.merged,
            vec![item(0x5001, 1), item(0x7001, 2), item(0x7002, 4)]
        );

        // Turning off gear_and_belts disables multi-gear stacking.
        rules.gear_and_belts = false;
        assert!(compute_free_layer_merge(&prev, &cur, &kinds, &rules).is_none());
    }

    #[test]
    fn multi_gear_stacks_belt_pouch_buckle_and_holster() {
        let kinds = sample_piece_kinds();
        let rules = LayerRules::default();
        // Player already stacked Belt (0x7001) + Drop Leg Pouch (0x7002) + Pants (0x5001).
        let prev = vec![item(0x5001, 1), item(0x7001, 2), item(0x7002, 4)];
        // Player equips Leg Holster (0x7004) or another belt attachment and the menu strips both prior belt attachments.
        let cur = vec![item(0x5001, 1), item(0x7004, 1)];

        let outcome = compute_free_layer_merge(&prev, &cur, &kinds, &rules)
            .expect("should preserve both belt and drop leg pouch alongside holster");
        assert_eq!(outcome.preserved_count, 2);
        assert_eq!(outcome.reason, "Gear & Belts");
        assert_eq!(
            outcome.merged,
            vec![item(0x5001, 1), item(0x7001, 2), item(0x7002, 4), item(0x7004, 1)]
        );

        // Wearing Belt + Drop Leg Pouch and putting on a Jacket (0x1002) keeps the gear too.
        let prev2 = vec![item(0x5001, 1), item(0x7001, 2), item(0x7002, 4)];
        let cur2 = vec![item(0x1002, 3), item(0x5001, 1)];
        let outcome2 = compute_free_layer_merge(&prev2, &cur2, &kinds, &rules)
            .expect("should preserve gear & belts when equipping outerwear");
        assert_eq!(outcome2.preserved_count, 2);
        assert_eq!(
            outcome2.merged,
            vec![item(0x1002, 3), item(0x5001, 1), item(0x7001, 2), item(0x7002, 4)]
        );
    }

    #[test]
    fn gear_belt_browse_category_and_kind_mapping() {
        assert!(LayerKind::BROWSE_CATS.contains(&LayerKind::GearBelt));
        assert_eq!(LayerKind::GearBelt.label(), "Gear, Belts & Attachments");
        for kind_hash in [
            0x2BBA_24D3, // beltbuckles
            0xCB93_90D3, // beltattachments
            0xE193_801E, // holstersleg
            0x9BD3_32FB, // holstersshoulder
            0xBC87_A0F7, // slings
            0xE6D5_B700, // gunstraps
            0xA478_703E, // lights
            0x2558_4DB6, // camera
            0xA0D2_7180, // backpacks
            0x9EE0_C21A, // loot_bag
            0x36F7_8B53, // bagstraps
        ] {
            assert_eq!(layer_kind_for_hash(kind_hash), Some(LayerKind::GearBelt));
        }
    }

    #[test]
    fn npc_cache_parses_embedded_index() {
        let cache = NpcCache::parse(NPC_CACHE_BYTES).expect("npc_cache.bin should parse");
        assert!(!cache.sources.is_empty());
        assert!(!cache.pieces.is_empty());
    }
}
