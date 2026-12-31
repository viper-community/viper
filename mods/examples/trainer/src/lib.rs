//! VIper Pro Trainer v2.
//!
//! Categorised menu (F4 or M): Player, Vehicles, Weapons, Character, Teleport, World,
//! Debug. Navigation: arrows or numpad (move), Left/Right (change a value), PageUp/PageDown
//! (page), Enter, Escape/Backspace.
//!
//! Every row has a stable id, and the handler works on ids. The menu remembers the player's
//! toggles and values (`remember.<page>.<row>` in the mod's store) and hands them back after a
//! restart; any row can be put on a key from the open menu. Each row carries its status
//! (Verified / Experimental / Unavailable) from live measurements: see README.md.
//!
//! Hotkeys: F4 or M opens the trainer menu; Home starts or ends Auto Drive to the map waypoint
//! (`auto_drive`). Simple quick actions (`spawn_vehicle`,
//! `give_weapons`, `clear_wanted`, `never_wanted`, `invincible`, `spawn_companion`,
//! `spawn_prop`, `inspect`, `look`, `teleport_waypoint`) are unbound by default so
//! F5–F12 stay free for other mods, and can be bound in VIper Launcher -> Key Bindings
//! or `[keys]` in `mods/viper_trainer.toml`.
//!
//! Settings (`[mod]` in viper.toml):
//! * `vehicle`: vehicle to spawn with `spawn_vehicle`, by display name or 64-bit model hash.
//!   Default: nearest vehicle, or the first loadable vehicle-cheat model.
//! * `companion` / `prop`: 64-bit ped/object model hashes for `spawn_companion` / `spawn_prop`.
//!   Default: nearest ped (or player) / the nearest prop whose model is loaded.
//! * `weapons`: comma-separated weapon names or 32-bit hashes for `give_weapons`; `ammo` (default 250).
//!   Default: equips the first pistol.
//!
//! **Multiplayer.** While a multiplayer session says its server has cheats off
//! (`viper::host::cheats_allowed()` is `false`), the cheat pages (Player, Vehicles, Weapons,
//! Character, Teleport, World) and the quick actions but `inspect` / `look` refuse with a notice
//! (a changed toggle or value goes back), remembered values are not applied, and the toggles and
//! helpers already running (invincible, proofs, infinite ammo, flight...) are switched off once.
//! Debug stays open.
//!
//! Every native/API used here is verified in this repository. Unverified natives
//! (SET_ENTITY_VISIBLE, collision/freeze/undriveable/doors-locked) are NOT invented;
//! where the SDK has no exact native we use the verified substitutes (alpha reset,
//! repair, engine-on, flip-upright) and log the limitation.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

mod autodrive;
mod mission_markers;
mod smart_autodrive;
mod char_extras;
mod data;
mod extender_menu;
mod sandbox_props;
mod story_flow;
mod veh_extras;
mod weapon_repair;
mod world_extras;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::sync::atomic::{AtomicBool, Ordering};

use viper::appearance::{Item, Outfit};
use viper::commands;
use viper::menu::{self, Event, Menu, MenuHandler, Page, Row, RowValue, Status};
use viper::vehicle::CHEAT_TABLE;
use viper::{
    catalog, CriminalStatus, DamageType, Error, Game, Key, Mod, Model, RelationshipLevel, Result, ScriptHandle, TaskId, Vec3,
    VehicleModel, Weapon, WeaponModel,
};
use viper::__private::rt::command::{self as raw, Args, Handle};
use viper::__private::rt::link::game_addr;
use viper::i18n::Strings;

/// The trainer's package version from `Cargo.toml` (shown in the menu `Version` row).
const MOD_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The trainer's in-game text, one table per language the menu can draw (`i18n/*.toml`).
static TR: Strings = Strings::new(&[
    ("en", include_str!("../i18n/en.toml")),
    ("es", include_str!("../i18n/es.toml")),
    ("pt-BR", include_str!("../i18n/pt-BR.toml")),
    ("fr", include_str!("../i18n/fr.toml")),
    ("de", include_str!("../i18n/de.toml")),
    ("it", include_str!("../i18n/it.toml")),
    ("ru", include_str!("../i18n/ru.toml")),
    ("pl", include_str!("../i18n/pl.toml")),
    ("tr", include_str!("../i18n/tr.toml")),
    ("uk", include_str!("../i18n/uk.toml")),
    ("nl", include_str!("../i18n/nl.toml")),
    ("cs", include_str!("../i18n/cs.toml")),
    ("sv", include_str!("../i18n/sv.toml")),
    ("da", include_str!("../i18n/da.toml")),
    ("nb", include_str!("../i18n/nb.toml")),
    ("fi", include_str!("../i18n/fi.toml")),
    ("ro", include_str!("../i18n/ro.toml")),
    ("hu", include_str!("../i18n/hu.toml")),
    ("el", include_str!("../i18n/el.toml")),
    ("id", include_str!("../i18n/id.toml")),
    ("vi", include_str!("../i18n/vi.toml")),
]);

/// "on" / "off" in the player's language.
fn on_off(on: bool) -> String {
    TR.t(if on { "state.on" } else { "state.off" })
}

/// A toggle's "<name>: on/off" notification (`key` has a `{state}` placeholder).
fn toggled(key: &str, on: bool) -> String {
    TR.f(key, &[("state", &on_off(on))])
}

/// The player-facing text for a reason this mod gives in an [`Error`] (`Refused("...")`), or the
/// reason itself when it isn't one of the trainer's.
fn reason_text(why: &str) -> String {
    let key = match why {
        "no waypoint on the map" => "reason.no_waypoint",
        "unexpected wallet cap data (other game version?)" => "reason.wallet_cap_unexpected",
        "wallet and bank share one balance on this save" => "reason.wallet_bank_shared",
        "no cash in the wallet slot" => "reason.wallet_slot_empty",
        "no cash in the wallet to take" => "reason.wallet_nothing_to_take",
        "failed to begin inventory transaction" => "reason.inventory_transaction",
        "the wallet refused to give the cash up" => "reason.wallet_refused",
        _ => return why.into(),
    };
    TR.t(key)
}

/// An error in the player's language: [`Error::localized`], with the trainer's own reasons
/// translated too.
fn error_text(e: &Error) -> String {
    let text = e.localized();
    match e {
        Error::Refused(w) | Error::InvalidArgument(w) | Error::Failed(w) => {
            let t = reason_text(w);
            if t != *w { text.replace(w, &t) } else { text }
        }
        _ => text,
    }
}

/// A position's coordinate, as shown (one decimal).
fn coord(v: f32) -> String {
    format!("{v:.1}")
}

// Verified GTA VI (build 1.0.2.1) native hashes for player attributes & Focus / Special Ability.
const HASH_GET_ATTRIBUTE_RANK: u64 = 0xD6FB_F21F_5B37_1DC1;
const HASH_SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B8_2B1A_A25E_D1FD;
const HASH_GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const HASH_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB6_83FC_651C_CE47;
const HASH_GET_CHAR_STAT_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const HASH_SET_CHAR_ATTRIBUTE_POINTS: u64 = 0xC944_1974_E6FA_0BD7;
const HASH_VI_CHARGE_SPECIAL_ABILITY: u64 = 0x8C63_A232_9E25_363C;
const HASH_VI_FILL_SPECIAL_ABILITY_PART: u64 = 0xFBAE_C255_4BC0_3245;
const HASH_SPECIAL_ABILITY_SET_DISABLED: u64 = 0x10FE_878A_519C_8447;
const HASH_RESTORE_PED_STAMINA: u64 = 0x7640_5DE0_98A9_7F2F;
const HASH_GET_PED_MAX_STAMINA: u64 = 0x49EC_11AA_34BD_501D;

// Verified GTA VI 1.0.2.1 ePedAttribute IDs for No Hunger.
// Negative status attributes: 0 = clear / well-fed, 100 = starving / fatigued / sick.
const ATTR_HUNGER: i32 = 9; // SA_Hunger
const ATTR_FATIGUE: i32 = 10; // SA_Fatigued
const ATTR_BODY_WEIGHT: i32 = 14; // SA_BodyWeight (0..100, 50 = healthy/well-fed)
const ATTR_OVERFED: i32 = 15; // SA_Overfed
const ATTR_SICKNESS: i32 = 16; // SA_Sickness
const ATTR_HEALTH_REGEN: i32 = 24; // PA_HealthRegeneration (0..100)
const ATTR_STAMINA_REGEN: i32 = 25; // PA_StaminaRegeneration (0..100)
const ATTR_MELEE_STAMINA_REGEN: i32 = 26; // PA_MeleeStaminaRegeneration (0..100)
const ATTR_SPECIAL_ABILITY_REGEN: i32 = 27; // PA_SpecialAbilityRegeneration (0..100)

/// The attributes Max All Stats raises (ePedAttribute ids): health, stamina, melee stamina and focus
/// (0..3), strength and grit (19, 20), the four regeneration rates (24..27), body muscle (29), the four
/// maximum bars (30..33) and shooting skill (35).
const MAX_PED_ATTRIBUTES: &[i32] = &[0, 1, 2, 3, 19, 20, 24, 25, 26, 27, 29, 30, 31, 32, 33, 35];
/// The highest rank of every attribute in [`MAX_PED_ATTRIBUTES`].
///
/// Evidence: measured 2026-12-12 on the headless game (Jason's save). Writing 1000 through
/// SET_CHAR_ATTRIBUTE_POINTS read back as rank 100 for every one of them (the game clamps), health
/// rank 75 -> 100 took the max health 150 -> 200 and max stamina went 40.8 -> 68.0. The values the
/// row wrote before (25 for health, 10 for stamina) were below the save's own ranks and lowered them.
const MAX_ATTRIBUTE_RANK: i32 = 100;

#[derive(Default)]
struct StatsNatives {
    resolved: bool,
    get_attr_rank: Option<usize>,
    set_attr_base_rank: Option<usize>,
    get_player_index: Option<usize>,
    get_player_char_hash: Option<usize>,
    get_char_stat_id: Option<usize>,
    set_char_attr_pts: Option<usize>,
    charge_special: Option<usize>,
    fill_special_part: Option<usize>,
    set_special_disabled: Option<usize>,
    restore_stamina: Option<usize>,
    get_max_stamina: Option<usize>,
}

impl StatsNatives {
    fn ensure(&mut self) {
        if self.resolved {
            return;
        }
        self.resolved = true;
        // SAFETY: runs inside VIper's game hook on a verified patched image.
        let idx = unsafe { raw::index_running_game() };
        let find = |h: u64| {
            idx.binary_search_by_key(&h, |e| e.0)
                .ok()
                .map(|i| game_addr(idx[i].1))
        };
        self.get_attr_rank = find(HASH_GET_ATTRIBUTE_RANK);
        self.set_attr_base_rank = find(HASH_SET_ATTRIBUTE_BASE_RANK);
        self.get_player_index = find(HASH_GET_PLAYER_INDEX);
        self.get_player_char_hash = find(HASH_VI_GET_PLAYER_CHARACTER_HASH);
        self.get_char_stat_id = find(HASH_GET_CHAR_STAT_ID);
        self.set_char_attr_pts = find(HASH_SET_CHAR_ATTRIBUTE_POINTS);
        self.charge_special = find(HASH_VI_CHARGE_SPECIAL_ABILITY);
        self.fill_special_part = find(HASH_VI_FILL_SPECIAL_ABILITY_PART);
        self.set_special_disabled = find(HASH_SPECIAL_ABILITY_SET_DISABLED);
        self.restore_stamina = find(HASH_RESTORE_PED_STAMINA);
        self.get_max_stamina = find(HASH_GET_PED_MAX_STAMINA);
    }

    fn current_char_stat_id(&self) -> Option<i32> {
        let h_pi = self.get_player_index?;
        let h_ch = self.get_player_char_hash?;
        let h_id = self.get_char_stat_id?;
        let player_idx = unsafe { raw::invoke(h_pi, &Args::new(), 1) }.i32();
        let mut a = Args::new();
        a.i32(player_idx);
        let char_hash = unsafe { raw::invoke(h_ch, &a, 1) }.i32();
        let mut b = Args::new();
        b.i32(char_hash);
        Some(unsafe { raw::invoke(h_id, &b, 1) }.i32())
    }

    fn set_char_attr_pts(&self, char_stat_id: i32, attr: i32, points: i32) {
        if let Some(h) = self.set_char_attr_pts {
            let mut a = Args::new();
            a.i32(char_stat_id).i32(attr).i32(points);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn get_attr_rank(&self, ped: Handle, attr: i32) -> Option<i32> {
        let h = self.get_attr_rank?;
        let mut a = Args::new();
        a.handle(ped).i32(attr);
        Some(unsafe { raw::invoke(h, &a, 1) }.i32())
    }

    fn set_attr_base_rank(&self, ped: Handle, attr: i32, rank: i32) {
        if let Some(h) = self.set_attr_base_rank {
            let mut a = Args::new();
            a.handle(ped).i32(attr).i32(rank);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn charge_special(&self, ped: Handle, ability_type: i32, amount: f32) {
        if let Some(h) = self.charge_special {
            let mut a = Args::new();
            a.handle(ped)
                .i32(ability_type)
                .f32(amount)
                .bool(true)
                .bool(true);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn fill_special_part(&self, ped: Handle, ability_type: i32, part: i32) {
        if let Some(h) = self.fill_special_part {
            let mut a = Args::new();
            a.handle(ped).i32(ability_type).i32(part);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn set_special_disabled(&self, ped: Handle, ability_type: i32, disabled: bool) {
        if let Some(h) = self.set_special_disabled {
            let mut a = Args::new();
            a.handle(ped).i32(ability_type).bool(disabled);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn restore_stamina(&self, ped: Handle, amount: f32) {
        if let Some(h) = self.restore_stamina {
            let mut a = Args::new();
            a.handle(ped).f32(amount);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn get_max_stamina(&self, ped: Handle) -> Option<f32> {
        let h = self.get_max_stamina?;
        let mut a = Args::new();
        a.handle(ped);
        Some(unsafe { raw::invoke(h, &a, 1) }.f32())
    }

    fn refill_focus(&self, ped: Handle) {
        for ability_type in 0..=1 {
            self.set_special_disabled(ped, ability_type, false);
            for part in 0..=2 {
                self.fill_special_part(ped, ability_type, part);
            }
            self.charge_special(ped, ability_type, 100.0);
        }
    }

    /// Gentle periodic focus top-up: only calls `VI_CHARGE_SPECIAL_ABILITY`
    /// (omits `set_special_disabled` / `fill_special_part`, which interfere with
    /// pressing both sticks to activate Focus).
    fn top_up_focus_gentle(&self, ped: Handle) {
        for ability_type in 0..=1 {
            self.charge_special(ped, ability_type, 100.0);
        }
    }

    /// Clears hunger, fatigue, overfed & sickness, keeps body weight healthy (>= 50),
    /// and keeps all 4 regen attributes (#24..#27) at 100% for whichever protagonist
    /// (Jason or Lucia) is currently active.
    fn apply_no_hunger(&self, ped: Handle) {
        let cid = self.current_char_stat_id();
        let set = |attr: i32, val: i32| {
            if let Some(cid) = cid {
                self.set_char_attr_pts(cid, attr, val);
            } else {
                self.set_attr_base_rank(ped, attr, val);
            }
        };
        set(ATTR_HUNGER, 0);
        set(ATTR_FATIGUE, 0);
        set(ATTR_OVERFED, 0);
        set(ATTR_SICKNESS, 0);

        let cur_weight = self.get_attr_rank(ped, ATTR_BODY_WEIGHT).unwrap_or(0);
        if cur_weight < 50 {
            set(ATTR_BODY_WEIGHT, 50);
        }

        set(ATTR_HEALTH_REGEN, 100);
        set(ATTR_STAMINA_REGEN, 100);
        set(ATTR_MELEE_STAMINA_REGEN, 100);
        set(ATTR_SPECIAL_ABILITY_REGEN, 100);
    }
}

fn max_all_stats(g: &Game<'_>, natives: &mut StatsNatives) -> Result<()> {
    natives.ensure();
    let me = g.player()?;
    let ped_handle = me.entity().handle()?;
    let char_stat_id = natives.current_char_stat_id();

    for &attr in MAX_PED_ATTRIBUTES {
        if let Some(cid) = char_stat_id {
            natives.set_char_attr_pts(cid, attr, MAX_ATTRIBUTE_RANK);
        } else {
            natives.set_attr_base_rank(ped_handle, attr, MAX_ATTRIBUTE_RANK);
        }
    }

    if let Ok(max_hp) = me.max_health() {
        let _ = me.set_health(max_hp);
    }
    let max_s = natives.get_max_stamina(ped_handle).unwrap_or(100.0).max(100.0);
    natives.restore_stamina(ped_handle, max_s);
    let _ = me.set_accuracy(100);
    natives.refill_focus(ped_handle);

    viper::log!("trainer: max_all_stats applied (char_stat_id={:?})", char_stat_id);
    let _ = g.notify(&TR.t("player.max_stats_done"));
    Ok(())
}

fn start_infinite_focus_task(g: &Game<'_>, natives: Rc<RefCell<StatsNatives>>) -> TaskId {
    {
        let mut n = natives.borrow_mut();
        n.ensure();
        if let Ok(me) = g.player() {
            if let Ok(h) = me.entity().handle() {
                n.top_up_focus_gentle(h);
            }
        }
    }
    g.every(200, move |g| {
        let mut n = natives.borrow_mut();
        n.ensure();
        if let Ok(me) = g.player() {
            if let Ok(h) = me.entity().handle() {
                n.top_up_focus_gentle(h);
            }
        }
        Ok(viper::Flow::Continue)
    })
}

fn start_no_hunger_task(g: &Game<'_>, natives: Rc<RefCell<StatsNatives>>) -> TaskId {
    {
        let mut n = natives.borrow_mut();
        n.ensure();
        if let Ok(me) = g.player() {
            if let Ok(h) = me.entity().handle() {
                n.apply_no_hunger(h);
            }
        }
    }
    g.every(250, move |g| {
        let mut n = natives.borrow_mut();
        n.ensure();
        if let Ok(me) = g.player() {
            if let Ok(h) = me.entity().handle() {
                n.apply_no_hunger(h);
            }
        }
        Ok(viper::Flow::Continue)
    })
}

/// Low-level GTA VI 1.0.2.1 inventory bindings for the cash wallet: its cap (the `CURRENCY_CASH` item
/// definition's wallet limit) and taking cash out of the wallet slot (Set Wallet Cash).
mod bank {
    use core::ptr;
    use viper::{Error, Result};

    const CURRENCY_CASH: u32 = 0x7C40_7083;

    const SLOT_WALLET_CASH: u32 = 0x96F2_DE61;

    const RVA_LOCAL_PLAYER_PED: usize = 0x0AB5_6E38;
    const RVA_INVENTORY_GET: usize = 0x050A_B0D0;
    const RVA_INV_SLOT_ITEM_COUNT: usize = 0x00B1_EF00;
    const RVA_INV_IS_UNIFIED_CURRENCY: usize = 0x00B7_CB20;
    const RVA_SLOT_REGISTRY_FIND: usize = 0x0333_8D40;
    const RVA_INV_BEGIN_TXN: usize = 0x02EC_2410;
    const RVA_INV_SUBMIT_TXN: usize = 0x00DA_ABA0;
    // Withdrawal path, same as `bank-balance-editor`'s `remove_currency_from_slot`.
    const RVA_INV_FIND_PLACEMENTS_REMOVE: usize = 0x02EC_22C0;
    const RVA_INV_TXN_REMOVE: usize = 0x01D8_2990;
    const ITEM_REMOVE_REASON: u32 = 0x3B8F_078A;
    const REMOVE_OP_SIZE: usize = 0x40;
    const REMOVE_OP_REASON: usize = 0x10;
    const REMOVE_OP_KEY: usize = 0x18;
    const REMOVE_OP_COUNT: usize = 0x28;
    const REMOVE_OP_HASH: usize = 0x30;
    const RVA_GAME_FREE: usize = 0x04D9_C130;
    const RVA_INV_TXN_NONE: usize = 0x0AB3_CD80;

    const ENTITY_ID_OFFSET: usize = 0x9C;
    const INV_TXN_OBJECT_OFFSET: usize = 0x198;
    const TXN_OP_COUNT_OFFSET: usize = 0x16C;

    #[inline]
    fn plausible(p: usize) -> bool {
        p >= 0x1_0000 && p < 0x0000_7FFF_FFFF_FFFF
    }

    #[inline]
    fn addr(rva: usize) -> usize {
        viper::hooks::game_base().wrapping_add(rva)
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Placement {
        key_lo: u64,
        key_hi: u64,
        item_key_lo: u64,
        item_key_hi: u64,
        amount: i64,
        _pad28: u64,
        slot_id: u32,
        _pad34: u32,
    }

    const _: () = assert!(core::mem::size_of::<Placement>() == 0x38);

    impl Placement {
        const ZERO: Self = Self {
            key_lo: 0,
            key_hi: 0,
            item_key_lo: 0,
            item_key_hi: 0,
            amount: 0,
            _pad28: 0,
            slot_id: 0,
            _pad34: 0,
        };
    }

    #[repr(C, align(16))]
    struct PlacementVec {
        capacity: u32,
        count: u32,
        data: *mut Placement,
        inline_buf: [Placement; 4],
    }

    impl PlacementVec {
        fn new() -> Self {
            Self {
                capacity: 4,
                count: 0,
                data: ptr::null_mut(),
                inline_buf: [Placement::ZERO; 4],
            }
        }

        fn init_inline(&mut self) {
            self.capacity = 4;
            self.count = 0;
            self.data = self.inline_buf.as_mut_ptr();
        }

        unsafe fn cleanup(&mut self) {
            let inline_ptr = self.inline_buf.as_mut_ptr();
            if !self.data.is_null() && self.data != inline_ptr {
                let free_fn: extern "C" fn(*mut Placement) =
                    core::mem::transmute(addr(RVA_GAME_FREE));
                free_fn(self.data);
            }
            self.data = inline_ptr;
            self.count = 0;
            self.capacity = 4;
        }
    }

    #[repr(C, align(16))]
    struct RemoveOpBuf([u8; REMOVE_OP_SIZE]);

    // Item definition registry (same as `bank-balance-editor` v0.1.2: `ItemDef_Find` returns the
    // `CURRENCY_CASH` record; its per-location limit table is `{i64 max, u32 location}` x count).
    const RVA_ITEMDEF_REGISTRY: usize = 0x0ABB_75A0;
    const RVA_ITEMDEF_FIND: usize = 0x00B1_ED80;
    const ITEMDEF_REC_HASH: usize = 0x08;
    const ITEMDEF_REC_LIMITS: usize = 0x40;
    const ITEMDEF_REC_LIMIT_COUNT: usize = 0x48;
    const ITEMDEF_LIMIT_STRIDE: usize = 0x10;
    const ITEMDEF_LIMIT_KEY: usize = 0x08;
    /// Location key of the cash wallet's entry in `CURRENCY_CASH`'s limit table.
    const WALLET_LIMIT_KEY: u32 = 0xF824_8DC6;
    /// The game's own wallet cap.
    pub const GAME_WALLET_CAP: i64 = 20_000;

    /// Address of the wallet's `i64` cap in the `CURRENCY_CASH` item definition, if the record and
    /// its limit table look as expected.
    fn wallet_cap_slot() -> Option<usize> {
        unsafe {
            let registry = ptr::read_unaligned(addr(RVA_ITEMDEF_REGISTRY) as *const usize);
            if !plausible(registry) {
                return None;
            }
            let find: extern "C" fn(usize, u32) -> usize = core::mem::transmute(addr(RVA_ITEMDEF_FIND));
            let rec = find(registry, CURRENCY_CASH);
            if !plausible(rec) || ptr::read_unaligned((rec + ITEMDEF_REC_HASH) as *const u32) != CURRENCY_CASH {
                return None;
            }
            let table = ptr::read_unaligned((rec + ITEMDEF_REC_LIMITS) as *const usize);
            let n = ptr::read_unaligned((rec + ITEMDEF_REC_LIMIT_COUNT) as *const u16) as usize;
            if !plausible(table) || n == 0 || n > 256 {
                return None;
            }
            (0..n)
                .map(|i| table + i * ITEMDEF_LIMIT_STRIDE)
                .find(|&e| ptr::read_unaligned((e + ITEMDEF_LIMIT_KEY) as *const u32) == WALLET_LIMIT_KEY)
        }
    }

    /// The wallet cap the game applies now (`None` if the item data isn't loaded or doesn't match).
    pub fn wallet_cap() -> Option<i64> {
        wallet_cap_slot().map(|e| unsafe { ptr::read_unaligned(e as *const i64) })
    }

    /// Sets the wallet cap. Refused when the current value is not one of `known` (the game's 20000
    /// and the caps this mod and `bank-balance-editor` offer): other data is left alone.
    pub fn set_wallet_cap(cap: i64, known: &[i64]) -> Result<i64> {
        let e = wallet_cap_slot().ok_or(Error::NotFound)?;
        unsafe {
            let cur = ptr::read_unaligned(e as *const i64);
            if cur == cap {
                return Ok(cur);
            }
            if !known.contains(&cur) {
                viper::log!("trainer: wallet cap entry holds {cur}, not a known cap; not touched");
                return Err(Error::Refused("unexpected wallet cap data (other game version?)"));
            }
            ptr::write_unaligned(e as *mut i64, cap);
            Ok(cur)
        }
    }

    pub fn active_inventory() -> Option<usize> {
        unsafe {
            let ped = ptr::read_unaligned(addr(RVA_LOCAL_PLAYER_PED) as *const usize);
            if !plausible(ped) {
                return None;
            }
            let entity_id = ptr::read_unaligned((ped + ENTITY_ID_OFFSET) as *const u32);
            if entity_id == 0 {
                return None;
            }
            let inv_get: extern "C" fn(u32) -> usize =
                core::mem::transmute(addr(RVA_INVENTORY_GET));
            let inv = inv_get(entity_id);
            plausible(inv).then_some(inv)
        }
    }

    fn is_unified_currency(inv: usize) -> bool {
        if !plausible(inv) {
            return false;
        }
        unsafe {
            let f: extern "C" fn(usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_IS_UNIFIED_CURRENCY));
            f(inv) != 0
        }
    }

    fn read_slot_balance(inv: usize, slot_hash: u32) -> i64 {
        if !plausible(inv) {
            return 0;
        }
        unsafe {
            let f: extern "C" fn(usize, u32, u32) -> i64 =
                core::mem::transmute(addr(RVA_INV_SLOT_ITEM_COUNT));
            f(inv, CURRENCY_CASH, slot_hash)
        }
    }

    unsafe fn resolve_txn_obj(inv: usize) -> usize {
        let q = ptr::read_unaligned((inv + INV_TXN_OBJECT_OFFSET) as *const usize);
        if plausible(q) { q } else { inv }
    }

    /// Queues one inventory transaction taking up to `amount` of `CURRENCY_CASH` out of
    /// `slot_hash` only (never another slot). Returns the queued amount.
    fn remove_currency_from_slot(inv: usize, slot_hash: u32, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        if !plausible(inv) {
            return Err(Error::NoInventory);
        }
        unsafe {
            let txn_obj = resolve_txn_obj(inv);
            let find_slot: extern "C" fn(u32) -> usize =
                core::mem::transmute(addr(RVA_SLOT_REGISTRY_FIND));
            let slot_ptr = find_slot(slot_hash);
            if !plausible(slot_ptr) {
                return Err(Error::NotFound);
            }

            let mut placements = PlacementVec::new();
            placements.init_inline();
            let find_rem: extern "C" fn(usize, u32, i64, *mut PlacementVec, usize, usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_FIND_PLACEMENTS_REMOVE));
            let ok = find_rem(txn_obj, CURRENCY_CASH, amount, &mut placements, slot_ptr, 0);
            if ok == 0 || placements.count == 0 || placements.data.is_null() {
                placements.cleanup();
                return Err(Error::Refused("no cash in the wallet to take"));
            }

            let begin_txn: extern "C" fn(usize, u32, u8) -> usize =
                core::mem::transmute(addr(RVA_INV_BEGIN_TXN));
            let mut txn = begin_txn(txn_obj, ITEM_REMOVE_REASON, 0);
            if !plausible(txn) {
                placements.cleanup();
                return Err(Error::Refused("failed to begin inventory transaction"));
            }

            let txn_remove: extern "C" fn(usize, *mut u8, u8) -> u8 =
                core::mem::transmute(addr(RVA_INV_TXN_REMOVE));
            let mut queued_amount: i64 = 0;
            for i in 0..placements.count as usize {
                let entry = *placements.data.add(i);
                if entry.slot_id == 0
                    || entry.key_lo == 0
                    || entry.key_hi == 0
                    || entry.item_key_lo == 0
                    || entry.item_key_hi == 0
                    || entry.amount <= 0
                {
                    continue;
                }
                let mut op = RemoveOpBuf([0u8; REMOVE_OP_SIZE]);
                let base = op.0.as_mut_ptr();
                ptr::write_unaligned(base.add(REMOVE_OP_REASON) as *mut u32, ITEM_REMOVE_REASON);
                ptr::write_unaligned(base.add(REMOVE_OP_KEY) as *mut [u64; 2], [entry.item_key_lo, entry.item_key_hi]);
                ptr::write_unaligned(base.add(REMOVE_OP_COUNT) as *mut i64, entry.amount);
                ptr::write_unaligned(base.add(REMOVE_OP_HASH) as *mut u32, CURRENCY_CASH);
                if txn_remove(txn, base, 0) != 0 {
                    queued_amount = queued_amount.saturating_add(entry.amount);
                }
            }

            let op_count = ptr::read_unaligned((txn + TXN_OP_COUNT_OFFSET) as *const u32);
            let none_id = ptr::read_unaligned(addr(RVA_INV_TXN_NONE) as *const u32);
            let mut out_txn_id = none_id;
            if op_count > 0 {
                let submit: extern "C" fn(usize, *mut u32, *mut usize) =
                    core::mem::transmute(addr(RVA_INV_SUBMIT_TXN));
                submit(txn_obj, &mut out_txn_id, &mut txn);
            } else {
                let vtbl = ptr::read_unaligned(txn as *const usize);
                if plausible(vtbl) {
                    let dtor: extern "C" fn(usize, u32) =
                        core::mem::transmute(ptr::read_unaligned((vtbl + 0x18) as *const usize));
                    dtor(txn, 1);
                }
            }
            placements.cleanup();

            if op_count > 0 && out_txn_id != none_id {
                Ok(queued_amount)
            } else {
                Err(Error::Refused("the wallet refused to give the cash up"))
            }
        }
    }

    /// Takes up to `amount` cash out of the player's cash wallet slot only (bank and stash slots are
    /// never touched). Refused on a unified-currency inventory, where the wallet slot also holds the
    /// bank balance.
    pub fn take_wallet_cash(inv: usize, amount: i64) -> Result<i64> {
        if is_unified_currency(inv) {
            return Err(Error::Refused("wallet and bank share one balance on this save"));
        }
        let in_wallet = read_slot_balance(inv, SLOT_WALLET_CASH);
        if in_wallet <= 0 {
            return Err(Error::Refused("no cash in the wallet slot"));
        }
        remove_currency_from_slot(inv, SLOT_WALLET_CASH, amount.min(in_wallet))
    }
}

/// Pocket cash caps offered on the Money page; the first is the game's own. The same list as
/// `bank-balance-editor`'s, so with both mods loaded neither touches a value it doesn't know, and
/// the periodic re-apply only ever raises the cap: the higher choice of the two wins, no fight.
const POCKET_CAPS: [i64; 5] = [bank::GAME_WALLET_CAP, 100_000, 1_000_000, 10_000_000, 100_000_000];
/// How often the chosen cap is re-applied (the item data can be reloaded, e.g. on a save load).
const POCKET_CAP_REAPPLY_MS: u64 = 5_000;
/// After this many re-applies in a row that found another mod's lower raised cap (an older
/// `bank-balance-editor` that enforces its own choice), the trainer stops re-applying until the
/// player picks a cap again.
const POCKET_CAP_MAX_FIGHTS: u32 = 3;

/// The pocket cash cap the player chose, shared by the menu and the re-apply task.
#[derive(Default)]
struct PocketCap {
    /// The chosen cap (0 before it was loaded = the game's).
    chosen: Cell<i64>,
    /// Re-applies in a row that found another mod's lower raised cap.
    fights: Cell<u32>,
    /// Set once `fights` passed [`POCKET_CAP_MAX_FIGHTS`].
    yielded: Cell<bool>,
}

impl PocketCap {
    fn chosen(&self) -> i64 {
        self.chosen.get().max(bank::GAME_WALLET_CAP)
    }

    /// Keeps the chosen cap applied, never lowering a higher known cap another mod set.
    fn keep(&self) {
        let want = self.chosen();
        if want <= bank::GAME_WALLET_CAP || self.yielded.get() {
            return;
        }
        let Some(cur) = bank::wallet_cap() else { return };
        if cur >= want {
            if cur == want {
                self.fights.set(0);
            }
            return;
        }
        if cur != bank::GAME_WALLET_CAP && POCKET_CAPS.contains(&cur) {
            let n = self.fights.get() + 1;
            self.fights.set(n);
            if n > POCKET_CAP_MAX_FIGHTS {
                self.yielded.set(true);
                viper::log!("trainer: another mod keeps the pocket cash cap at {cur}; leaving it");
                return;
            }
        }
        if let Ok(before) = bank::set_wallet_cap(want, &POCKET_CAPS) {
            if before != want {
                viper::log!("trainer: pocket cash cap {before} -> {want}");
            }
        }
    }

    /// The player picked `cap` on the Money page (the menu remembers the choice): apply it now
    /// (lowering is allowed here; a mod holding a higher cap raises it again on its next re-apply).
    fn choose(&self, cap: i64) -> Result<()> {
        self.chosen.set(cap);
        self.fights.set(0);
        self.yielded.set(false);
        let before = bank::set_wallet_cap(cap, &POCKET_CAPS)?;
        if before != cap {
            viper::log!("trainer: pocket cash cap {before} -> {cap}");
        }
        Ok(())
    }

    /// Starts the re-apply task (the menu hands the remembered choice to [`PocketCap::choose`]).
    fn start(self: &Rc<Self>, g: &Game<'_>) {
        let me = Rc::clone(self);
        g.every(POCKET_CAP_REAPPLY_MS, move |_| {
            me.keep();
            Ok(viper::Flow::Continue)
        });
    }

    /// Puts the game's cap back if the wallet still holds this trainer's (hot reload unload).
    fn restore(&self) {
        let want = self.chosen();
        if want > bank::GAME_WALLET_CAP && bank::wallet_cap() == Some(want) {
            let _ = bank::set_wallet_cap(bank::GAME_WALLET_CAP, &POCKET_CAPS);
        }
    }
}

fn pocket_cap_label(cap: i64) -> String {
    let d = dollars(cap.clamp(0, u32::MAX as i64) as u32);
    if cap == bank::GAME_WALLET_CAP { TR.f("money.cap_game", &[("amount", &d)]) } else { d }
}

/// The wallet cap the game applies now (the game's $20,000 if the item data can't be read).
fn current_wallet_cap() -> i64 {
    bank::wallet_cap().unwrap_or(bank::GAME_WALLET_CAP)
}

/// One step of filling the wallet to the current cap: gives what is missing, at most the
/// per-call maximum. Returns how much was asked for (0 = already full).
fn fill_wallet_step(g: &Game<'_>) -> Result<u32> {
    let me = g.player()?;
    let cap = current_wallet_cap().clamp(0, u32::MAX as i64) as u32;
    let have = me.cash().unwrap_or(0);
    if have >= cap {
        return Ok(0);
    }
    let amount = (cap - have).min(FILL_WALLET);
    me.give_cash(amount)?;
    Ok(amount)
}

/// Fills the wallet to the current cap. Cash lands on a later frame, so caps above the
/// per-call maximum are filled over a few ticks, each re-reading the balance.
fn fill_wallet(g: &Game<'_>) -> Result<()> {
    let cap = current_wallet_cap();
    match fill_wallet_step(g) {
        Ok(0) => {
            let _ = g.notify(&TR.f("money.wallet_full_at", &[("cap", &pocket_cap_label(cap))]));
            return Ok(());
        }
        Ok(_) => {}
        Err(Error::Refused(_)) => {
            let _ = g.notify(&TR.t("money.wallet_full"));
            return Ok(());
        }
        Err(e) => return Err(e),
    }
    let _ = g.notify(&TR.f("money.filling", &[("cap", &pocket_cap_label(cap))]));
    if cap > FILL_WALLET as i64 {
        let ticks = Cell::new(0u32);
        g.every(250, move |g| {
            let n = ticks.get() + 1;
            ticks.set(n);
            match fill_wallet_step(g) {
                Ok(a) if a > 0 && n < 40 => Ok(viper::Flow::Continue),
                _ => Ok(viper::Flow::Stop),
            }
        });
    }
    Ok(())
}

/// Presets on the Money page's "Set Wallet Cash" page: (row id, amount); `None` is half of the
/// current pocket cash cap.
const WALLET_SET_PRESETS: [(&str, Option<u32>); 6] = [
    ("wallet_0", Some(0)),
    ("wallet_10k", Some(10_000)),
    ("wallet_100k", Some(100_000)),
    ("wallet_1m", Some(1_000_000)),
    ("wallet_10m", Some(10_000_000)),
    ("wallet_half", None),
];

fn wallet_preset_amount(preset: Option<u32>) -> i64 {
    preset.map_or(current_wallet_cap() / 2, i64::from)
}

fn wallet_preset_label(preset: Option<u32>) -> String {
    match preset {
        Some(a) => dollars(a),
        None => TR.t("money.half_of_cap"),
    }
}

pub(crate) fn dollars_i64(amount: i64) -> String {
    dollars(amount.clamp(0, u32::MAX as i64) as u32)
}

/// One step toward a wallet balance of exactly `target`: gives what is missing (at most the
/// per-call maximum, the same way Fill wallet does) or takes the excess out of the wallet slot.
/// Returns the balance before the step, `None` when the wallet already holds `target`.
fn set_wallet_step(g: &Game<'_>, target: i64) -> Result<Option<i64>> {
    let me = g.player()?;
    let have = i64::from(me.cash()?);
    if have == target {
        return Ok(None);
    }
    if have < target {
        me.give_cash((target - have).min(FILL_WALLET as i64) as u32)?;
    } else {
        let inv = bank::active_inventory().ok_or(Error::NoInventory)?;
        bank::take_wallet_cash(inv, have - target)?;
    }
    Ok(Some(have))
}

/// Sets the cash wallet to exactly `target` (at most the current pocket cash cap), adding or
/// removing cash. Transactions land on a later frame, so each further step waits until the
/// previous one has changed the balance (never queues twice on a stale read).
pub(crate) fn set_wallet_cash(g: &Game<'_>, target: i64) -> Result<()> {
    let cap = current_wallet_cap();
    let target = target.clamp(0, cap);
    let label = dollars_i64(target);
    let queued_at = match set_wallet_step(g, target) {
        Ok(None) => {
            let _ = g.notify(&TR.f("money.wallet_already", &[("amount", &label)]));
            return Ok(());
        }
        Ok(Some(have)) => have,
        Err(Error::Refused(why)) => {
            let _ = g.notify(&TR.f("money.set_failed", &[("reason", &reason_text(why))]));
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let _ = g.notify(&TR.f("money.setting", &[("amount", &label)]));
    let last = Cell::new(queued_at);
    let waited = Cell::new(0u32);
    let steps = Cell::new(1u32);
    g.every(250, move |g| {
        let have = i64::from(g.player()?.cash()?);
        if have == target {
            let _ = g.notify(&TR.f("money.wallet_now", &[("amount", &label)]));
            return Ok(viper::Flow::Stop);
        }
        if have == last.get() {
            // The last transaction hasn't landed yet.
            waited.set(waited.get() + 1);
            if waited.get() >= 20 {
                let _ = g.notify(&TR.f("money.wallet_stopped", &[("amount", &dollars_i64(have)), ("target", &label)]));
                return Ok(viper::Flow::Stop);
            }
            return Ok(viper::Flow::Continue);
        }
        if steps.get() >= 20 {
            let _ = g.notify(&TR.f("money.wallet_short", &[("amount", &dollars_i64(have)), ("target", &label)]));
            return Ok(viper::Flow::Stop);
        }
        waited.set(0);
        steps.set(steps.get() + 1);
        match set_wallet_step(g, target) {
            Ok(Some(h)) => {
                last.set(h);
                Ok(viper::Flow::Continue)
            }
            _ => {
                let _ = g.notify(&TR.f("money.wallet_now", &[("amount", &dollars_i64(have))]));
                Ok(viper::Flow::Stop)
            }
        }
    });
    Ok(())
}

/// Keeps the player's cash wallet filled to the pocket cash cap.
///
/// Wallet only: on the save tested 2026-12-12 every bank slot refused a deposit made the way the
/// wallet and stash deposits are (stash 2,480 -> 2,580 and wallet 0 -> 1,000 landed; the primary and
/// alternative bank slots refused even $100, the secondary one isn't registered).
fn start_auto_money_task(g: &Game<'_>) -> TaskId {
    let _ = fill_wallet_step(g);
    g.every(2000, |g| {
        let _ = fill_wallet_step(g);
        Ok(viper::Flow::Continue)
    })
}

const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);
const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);

const LUCIA_DEFAULT_OUTFIT: &[(u32, u32)] = &[
    (0xA1D9_59D6, 0x44E2_1C90), (0xADB2_06B7, 0x44E2_1C90), (0x9B09_8D4E, 0x44E2_1C90),
    (0x144E_6EE3, 0x44E2_1C90), (0x9A20_772D, 0x44E2_1C90), (0x343C_3D48, 0x44E2_1C90),
    (0x07D2_7AF3, 0x44E2_1C90), (0x492E_EE75, 0x44E2_1C90), (0x2E50_B2E8, 0x44E2_1C90),
    (0x20B0_FCC8, 0x44E2_1C90), (0x117D_2B10, 0x44E2_1C90), (0x09EE_558B, 0x44E2_1C90),
    (0x3556_A951, 0x44E2_1C90), (0xC59B_1098, 0x44E2_1C90), (0x5305_781B, 0x44E2_1C90),
    (0x9D40_F390, 0x44E2_1C90), (0x776B_20B8, 0x44E2_1C90), (0x72C8_3830, 0x44E2_1C90),
    (0x9DF0_6B83, 0x44E2_1C90), (0xC4A5_0FF5, 0x44E2_1C90), (0x1058_A252, 0x44E2_1C90),
    (0x5BA5_864B, 0x44E2_1C90), (0x4940_0CA6, 0x44E2_1C90), (0x446B_58A5, 0x44E2_1C90),
    (0xAFA8_B4C2, 0x44E2_1C90), (0x375A_F2F1, 0x44E2_1C90), (0xF4D3_656B, 0x44E2_1C90),
    (0x208B_D7C4, 0x44E2_1C90), (0xE569_0C42, 0x2B48_7652), (0xFC2E_F652, 0x44E2_1C90),
];

const JASON_DEFAULT_OUTFIT: &[(u32, u32)] = &[
    (0x41BC_0FED, 0x502D_63B8), (0x025F_155A, 0x44E2_1C90), (0x0A10_293E, 0x44E2_1C90),
    (0x1AA4_451F, 0x44E2_1C90), (0x1FFA_54DC, 0x44E2_1C90), (0x2578_9079, 0x44E2_1C90),
    (0x32FE_9E34, 0x44E2_1C90), (0x38C9_2BD2, 0x44E2_1C90), (0x4043_69B4, 0x44E2_1C90),
    (0x4763_F298, 0x44E2_1C90), (0x55A0_8B23, 0x44E2_1C90), (0x5D08_BCE5, 0x44E2_1C90),
    (0x6F26_D753, 0x44E2_1C90), (0x7697_8833, 0x44E2_1C90), (0x7D49_E472, 0x339E_BDBA),
    (0x8797_57F2, 0x44E2_1C90), (0x9035_5D25, 0x44E2_1C90), (0x97CE_A2B6, 0x44E2_1C90),
    (0x9B35_5F82, 0x44E2_1C90), (0x9BB2_92B4, 0x44E2_1C90), (0xAF03_009B, 0x44E2_1C90),
    (0xAF85_056D, 0x44E2_1C90), (0xB0D5_2151, 0x44E2_1C90), (0xB202_4167, 0x44E2_1C90),
    (0xB543_C553, 0x44E2_1C90), (0xB9BA_B173, 0x44E2_1C90), (0xBB79_5106, 0x44E2_1C90),
    (0xBDBF_EF4D, 0x44E2_1C90), (0xBF43_D9DD, 0x44E2_1C90), (0xC8C7_3DA0, 0x44E2_1C90),
    (0xCA00_E972, 0x44E2_1C90), (0x8595_C4C1, 0x44E2_1C90), (0x6BFB_DC1A, 0x44E2_1C90),
    (0x6550_0366, 0x44E2_1C90),
];

pub(crate) fn restore_default_body_outfit(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let model = me.model()?;
    let (name, items): (&'static str, &[(u32, u32)]) = if model == LUCIA_MODEL {
        ("Lucia", LUCIA_DEFAULT_OUTFIT)
    } else if model == JASON_MODEL {
        ("Jason", JASON_DEFAULT_OUTFIT)
    } else {
        let _ = g.notify(&TR.t("player.body_switch_first"));
        return Ok(());
    };
    let outfit = Outfit::new(g)?;
    for &(hash, variant) in items {
        let _ = outfit.add(g, Item { hash, variant });
    }
    outfit.apply(g, &me, move |g, res| {
        outfit.release(g);
        match res {
            Ok(()) => {
                let _ = g.notify(&TR.f("player.body_restored", &[("name", name)]));
            }
            Err(_) => {
                let _ = g.notify(&TR.f("player.body_failed", &[("name", name)]));
            }
        }
        Ok(())
    })
}

/// How the relationship tier is held (the task in `Trainer::relationship_task` keeps it).
#[derive(Clone, Copy, Default)]
enum RelationshipMode {
    #[default]
    Natural,
    Locked(RelationshipLevel),
    /// Raised freely, never lowered.
    PreventDecrease,
}

const SPAWN_DISTANCE_M: f32 = 6.0;
/// How far ahead a vehicle appears when the player is driving already (clear of its nose); it is
/// placed, not entered (issue #7, from #8).
const SPAWN_DISTANCE_DRIVING_M: f32 = 7.0;
const COMPANION_DISTANCE_M: f32 = 3.0;
const PROP_DISTANCE_M: f32 = 2.0;
const COPY_RADIUS_M: f32 = 80.0;
const MENU_AMMO: u32 = 250;
const CLEAR_RADIUS: f32 = 60.0;
const INSPECT_RADIUS: f32 = 60.0;
const FAST_RUN: f32 = 1.5;
const POWER_PERCENT: f32 = 50.0;
/// The engine pull multiplier More Power holds while on.
const POWER_MULTIPLIER: f32 = 2.0;
const BOOST_SPEED: f32 = 50.0;
const MODEL_WAIT_MS: u64 = 6000;

// Character model hashes, verified in our playtests (see docs on player_ped).
const JASON: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);

// A known-safe on-foot spot recorded in viper.log from the verified playtest.
const SAFE_SPOT: Vec3 = Vec3 { x: -2340.3, y: -5543.8, z: 3.0 };

// Page ids (what `Event`s carry) and page keys (stable names: remembered values and rows on keys
// are stored under them, so they never change between versions or languages).
const MAIN: u32 = 0;
const PLAYER: u32 = 1;
const VEHICLES: u32 = 2;
const VEH_TYPES: u32 = 3;
const VEH_LIST: u32 = 4;
const WEAPONS: u32 = 5;
const WEAP_CAT: u32 = 6;
const CHARACTER: u32 = 7;
const TELEPORT: u32 = 8;
const TP_PRESETS: u32 = 9;
const WORLD: u32 = 10;
const INSPECTOR: u32 = 12;
const MONEY: u32 = 14;
const SAVED_VEHS: u32 = 15;
/// The "Set Wallet Cash" page (one row per [`WALLET_SET_PRESETS`] entry).
const WALLET_SET: u32 = 18;
/// Characters & Warp: other characters nearby to warp to or take control of.
const WARP_PEDS: u32 = 19;
const CONTROL_PEDS: u32 = 20;
const PROPS: u32 = 130;
const SANDBOX_HUB: u32 = 399;
/// A teleport slot's page is `TP_SLOT_BASE + slot`, a garage slot's `VEH_SLOT_BASE + slot`.
const TP_SLOT_BASE: u32 = 200;
const VEH_SLOT_BASE: u32 = 220;

/// Radius searched for other characters, and how many are listed.
const CHAR_SEARCH_RADIUS: f32 = 500.0;
const CHAR_LIST_LIMIT: usize = 25;
/// Props listed on World → Props: the models of the objects within this radius, at most this many.
const PROP_SEARCH_RADIUS: f32 = 80.0;
const PROP_LIST_LIMIT: usize = 40;

/// The eight teleport and garage slots: row ids on the Teleport and Garage pages, and the keys of
/// each slot's own page.
const SLOT_IDS: [&str; 8] = ["slot1", "slot2", "slot3", "slot4", "slot5", "slot6", "slot7", "slot8"];
const SPOT_PAGE_KEYS: [&str; 8] = ["spot1", "spot2", "spot3", "spot4", "spot5", "spot6", "spot7", "spot8"];
const GARAGE_PAGE_KEYS: [&str; 8] = ["garage1", "garage2", "garage3", "garage4", "garage5", "garage6", "garage7", "garage8"];

/// Clock speed choices on the World page: ms per game minute (`None` = the game's own speed).
const CLOCK_PRESETS: [Option<u32>; 6] = [None, Some(60_000), Some(30_000), Some(15_000), Some(2_000), Some(500)];
/// Game speed (slow motion) range: 1.0 is normal.
const GAME_SPEED_MIN: f64 = 0.1;
const GAME_SPEED_STEP: f64 = 0.1;
/// Gifts on the Money page: (row id, amount). The wallet holds at most the pocket cash cap ($20,000
/// in the game; larger gifts are cut to fit); "Fill wallet" gives what is missing up to the cap.
const MONEY_GIFTS: [(&str, u32); 3] = [("give_1k", 1_000), ("give_5k", 5_000), ("give_10k", 10_000)];
const FILL_WALLET: u32 = 10_000_000;

/// Times of day on the World page: (text key, hour).
const TIMES: [(&str, u32); 4] = [("world.morning", 8), ("world.noon", 12), ("world.evening", 19), ("world.night", 0)];
/// Vehicle categories: (row id, text key), in [`vehicle_category`]'s order.
const VEH_GROUPS: [(&str, &str); 13] = [
    ("all", "vehicle_group.all"),
    ("sports", "vehicle_group.sports"),
    ("muscle", "vehicle_group.muscle"),
    ("super", "vehicle_group.super"),
    ("sedans", "vehicle_group.sedans"),
    ("suvs", "vehicle_group.suvs"),
    ("motorcycles", "vehicle_group.motorcycles"),
    ("bicycles", "vehicle_group.bicycles"),
    ("boats", "vehicle_group.boats"),
    ("aircraft", "vehicle_group.aircraft"),
    ("emergency", "vehicle_group.emergency"),
    ("trucks", "vehicle_group.trucks"),
    ("misc", "vehicle_group.misc"),
];
/// Weapon categories: (row id, text key), in [`weapon_group_index`]'s order.
const WEAP_GROUPS: [(&str, &str); 10] = [
    ("all", "weapon_group.all"),
    ("melee", "weapon_group.melee"),
    ("pistols", "weapon_group.pistols"),
    ("smgs", "weapon_group.smgs"),
    ("shotguns", "weapon_group.shotguns"),
    ("rifles", "weapon_group.rifles"),
    ("snipers", "weapon_group.snipers"),
    ("heavy", "weapon_group.heavy"),
    ("throwables", "weapon_group.throwables"),
    ("misc", "weapon_group.misc"),
];
// Only the protagonist hash that rendered visibly in the verified playtest remains.
// Lucia/Mandy were removed: they switched but rendered invisible without a
// default-component-variation native in this build.
const CHARACTERS: [(&str, Model); 1] = [("Jason", JASON)];

// Linked on its own, this crate is a mod; inside a bundle (which sets `viper_bundle`) the bundle
// registers it.
#[cfg(not(viper_bundle))]
viper::register!(register);

/// The notice shown when a multiplayer server has cheats off.
fn cheats_off() -> String {
    TR.t("cheats.off")
}

/// When the cheats-off notice was last shown (game ms), so a burst of refused rows says it once.
static CHEATS_NOTICE_AT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// `true` (after a notice, at most one every 5 s) when cheats are denied: a multiplayer server
/// without cheats.
pub(crate) fn cheats_blocked(g: &Game<'_>) -> bool {
    if viper::host::cheats_allowed() {
        return false;
    }
    let now = g.now_ms();
    let last = CHEATS_NOTICE_AT.load(Ordering::Relaxed);
    if last == 0 || now.saturating_sub(last) >= 5_000 {
        CHEATS_NOTICE_AT.store(now.max(1), Ordering::Relaxed);
        let _ = g.notify(&cheats_off());
    }
    true
}

/// Whether a menu event is a cheat (refused while cheats are denied): the main page's categories
/// but Debug and Extender (read-only profiler), and anything done on their pages.
fn is_cheat_event(event: &Event, menu: &Menu) -> bool {
    match *event {
        Event::Selected { page: MAIN, .. } => {
            !matches!(
                event.row_id(menu),
                Some("debug" | "extender" | "auto_load" | "unlock_exp" | "save_settings" | "version")
            )
        }
        Event::Selected { page, .. }
        | Event::Toggled { page, .. }
        | Event::Changed { page, .. }
        | Event::Side { page, .. }
        | Event::Search { page, .. } => {
            page != MAIN && page != INSPECTOR && !extender_menu::is_readonly_page(page)
        }
        _ => false,
    }
}

/// Whether Auto-Load on Startup is enabled (`menu.auto_load` in `store.txt`, defaults to `true`).
fn auto_load_enabled(g: &Game<'_>) -> bool {
    !matches!(
        g.store().get("menu.auto_load").as_deref(),
        Some("0" | "false" | "FALSE" | "off" | "OFF")
    )
}

/// Whether Experimental (EXP) rows are unlocked in the mod's store (`menu.experimental = 1`).
fn experimental_unlocked(g: &Game<'_>) -> bool {
    g.store().get("menu.experimental").as_deref() == Some("1")
}

/// Number of remembered trainer settings currently stored (`remember.*` keys in `store.txt`).
fn count_remembered_settings(g: &Game<'_>) -> usize {
    g.store().keys().iter().filter(|k| k.starts_with("remember.")).count()
}

/// Whether a migrated `<page>.<id>` key refers to a `Status::Experimental` row.
fn is_migrated_exp_key(page_and_id: &str) -> bool {
    matches!(
        page_and_id,
        "player.infinite_ammo"
            | "player.infinite_stamina"
            | "player.fast_run"
            | "player.bulletproof"
            | "player.everyone_ignores"
            | "player.infinite_focus"
            | "weapons.max_accuracy"
            | "world.weather"
            | "world.skip_checkpoint"
            | "world.clock_hud"
            | "world.clock_24h"
            | "auto_drive.smart_mode"
    )
}

pub fn register(m: &mut Mod) {
    m.author("VIper").description("Pro trainer: vehicles, weapons, character, teleport, world, tools");

    let configured_vehicle: Option<Choice> = m.setting("vehicle").map(|v| {
        let v = v.trim();
        match parse_hash(v) {
            Some(h) => Choice::Hash(h),
            None => Choice::Name(v.into()),
        }
    });
    let configured_weapons: Vec<Weapon> = match m.setting("weapons") {
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|w| match w.strip_prefix("0x").or_else(|| w.strip_prefix("0X")).map(|h| u32::from_str_radix(&h.replace('_', ""), 16)) {
                Some(Ok(hash)) => Weapon::from_hash(hash),
                _ => Weapon::from_name(w),
            })
            .collect(),
        None => Vec::new(),
    };
    let ammo = m.setting_u64("ammo").map_or(MENU_AMMO, |a| a.min(9999) as u32);
    if let Some(on) = m.setting_bool("auto_drive_mission_markers") {
        autodrive::set_mission_markers(on);
    }
    let configured_companion = m.setting("companion").and_then(parse_hash);
    let configured_prop = m.setting("prop").and_then(parse_hash);

    m.action("spawn_vehicle", Key::None, move |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        let model = match &configured_vehicle {
            Some(Choice::Hash(m)) => *m,
            Some(Choice::Name(name)) => match g.find_vehicle_models(name).first() {
                Some(v) => v.model,
                None => return Err(Error::NotFound),
            },
            None => nearest_vehicle_model(g)?,
        };
        spawn_vehicle(g, model, true)
    });

    m.action("fix_vehicle", Key::None, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        with_vehicle(g, |car| {
            car.repair()?;
            let _ = car.set_dirt(0.0);
            let _ = car.reset_alpha();
            let _ = g.notify(&TR.t("vehicles.repaired"));
            Ok(())
        })
    });

    m.action("give_weapons", Key::None, move |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        if !configured_weapons.is_empty() {
            let me = g.player()?;
            // The last weapon given is the one drawn, so give the first one last.
            for w in configured_weapons.iter().rev() {
                me.give_weapon(*w, ammo)?;
            }
            let _ = g.notify(&TR.t("weapons.given"));
            return Ok(());
        }
        let all = g.weapons();
        let pick = all
            .iter()
            .find(|w| weapon_group_index(&w.group, &w.label()) == 2)
            .or_else(|| all.first())
            .ok_or(Error::NotFound)?;
        equip_weapon(g, pick.weapon, pick.label(), ammo)
    });

    m.action("clear_wanted", Key::None, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        g.player()?.clear_wanted_level()?;
        let _ = g.notify(&TR.t("player.wanted_cleared"));
        Ok(())
    });

    m.action("invincible", Key::None, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        let me = g.player()?;
        let on = !me.is_invincible()?;
        me.set_invincible(on)?;
        viper::log!("invincible: {}", on);
        let _ = g.notify(&TR.t(if on { "player.invincible_on" } else { "player.invincible_off" }));
        Ok(())
    });

    m.action("never_wanted", Key::None, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        let me = g.player()?;
        let on = !never_wanted_state();
        me.never_wanted(on)?;
        set_never_wanted_state(on);
        let _ = g.notify(&TR.t(if on { "player.never_wanted_on" } else { "player.never_wanted_off" }));
        Ok(())
    });

    m.action("spawn_companion", Key::None, move |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        spawn_companion(g, configured_companion)
    });

    m.action("spawn_prop", Key::None, move |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        spawn_prop(g, configured_prop)
    });

    m.action("inspect", Key::None, inspect);
    m.action("look", Key::None, look);
    m.action("auto_drive", Key::Home, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        match autodrive::on_hotkey(g) {
            Ok(()) => viper::log!("auto drive key: active={}", autodrive::active()),
            Err(e) => {
                viper::log!("auto drive key: refused: {}", error_text(&e));
                let _ = g.notify(&format!("Auto Drive: {}", error_text(&e)));
            }
        }
        Ok(())
    });
    m.action("teleport_waypoint", Key::None, |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        if let Err(e) = waypoint_teleport(g) {
            let _ = g.notify(&TR.f("teleport.waypoint_failed", &[("reason", &error_text(&e))]));
        }
        Ok(())
    });
    let trainer = Rc::new(RefCell::new(Trainer { companion: configured_companion, prop: configured_prop, ..Trainer::default() }));
    let max_stats_natives = Rc::clone(&trainer.borrow().stats_natives);
    m.action("max_all_stats", Key::None, move |g| {
        if cheats_blocked(g) {
            return Ok(());
        }
        max_all_stats(g, &mut max_stats_natives.borrow_mut())
    });
    let pocket_cap = Rc::clone(&trainer.borrow().pocket_cap);
    let pocket_cap_unload = Rc::clone(&pocket_cap);
    let unload_trainer = trainer.clone();
    m.on_unload(move |g| {
        unload_trainer.borrow_mut().stand_down(g);
        unload_trainer.borrow_mut().story_flow.stand_down(g);
        pocket_cap_unload.restore();
        Ok(())
    });
    let stand_down_trainer = trainer.clone();
    m.on_start(move |g| {
        migrate_saved_settings(g);
        pocket_cap.start(g);
        {
            let mut tr = stand_down_trainer.borrow_mut();
            tr.story_flow.start_save_guard(g);
            tr.extender.load_saved(g);
        }
        // Joining a multiplayer server without cheats: what is running goes off, once.
        let st = stand_down_trainer.clone();
        let mut was_allowed = true;
        g.every(1000, move |g| {
            let allowed = viper::host::cheats_allowed();
            if was_allowed && !allowed {
                st.borrow_mut().stand_down(g);
                let _ = g.notify(&TR.t("cheats.off_switched"));
            }
            was_allowed = allowed;
            Ok(viper::Flow::Continue)
        });
        Ok(())
    });
    m.menu([Key::F4, Key::M], SharedTrainer(trainer));
}

/// The settings the trainer's old Settings page saved (`trainer.save.*`, applied at start when
/// `trainer.autoload` was on): (old key, page key, row id) of each toggle.
const OLD_SAVED_TOGGLES: [(&str, &str, &str); 15] = [
    ("trainer.save.invincible", "player", "invincible"),
    ("trainer.save.stamina", "player", "infinite_stamina"),
    ("trainer.save.fast_run", "player", "fast_run"),
    ("trainer.save.never_wanted", "player", "never_wanted"),
    ("trainer.save.inf_ammo", "player", "infinite_ammo"),
    ("trainer.save.everyone_ignores", "player", "everyone_ignores"),
    ("trainer.save.infinite_focus", "player", "infinite_focus"),
    ("trainer.save.no_hunger", "player", "no_hunger"),
    ("trainer.save.max_accuracy", "weapons", "max_accuracy"),
    ("trainer.save.auto_money", "money", "auto_fill"),
    ("trainer.save.traffic_ram", "vehicles", "traffic_ram"),
    ("trainer.save.auto_repair", "vehicles", "auto_repair"),
    ("trainer.save.warp_spawned", "vehicles", "warp"),
    ("trainer.save.clock_hud", "world", "clock_hud"),
    ("trainer.save.clock_hud_24h", "world", "clock_24h"),
];
/// Every key the old Settings page and Pocket Cash Cap wrote.
const OLD_SAVE_KEYS: [&str; 3] = ["trainer.autoload", "trainer.pocket_cash_cap", "trainer.save."];
/// How the menu reaches each page the old settings move to: `nav.<page key>` = the submenu row ids
/// from the first page, joined by the menu's separator (U+001F).
const MIGRATED_PAGE_PATHS: [(&str, &str); 6] = [
    ("main", ""),
    ("player", "player"),
    ("money", "player\u{1f}money"),
    ("vehicles", "vehicles"),
    ("weapons", "weapons"),
    ("world", "world"),
];

/// Moves the settings saved by older versions (Settings → Save Current Settings with Auto-Load on,
/// and the Pocket Cash Cap) into the menu's remembered values, once, so a player keeps them: VIper
/// hands remembered values back to the menu shortly after the start. The old keys are removed.
fn migrate_saved_settings(g: &Game<'_>) {
    let s = g.store();
    let keys = s.keys();
    let old: Vec<&String> = keys
        .iter()
        .filter(|k| OLD_SAVE_KEYS.iter().any(|o| if o.ends_with('.') { k.starts_with(o) } else { k.as_str() == *o }))
        .collect();
    if old.is_empty() {
        return;
    }
    let mut moved: Vec<(String, String)> = Vec::new();
    if s.get_bool("trainer.autoload").unwrap_or(false) {
        for (key, page, id) in OLD_SAVED_TOGGLES {
            if s.get_bool(key).unwrap_or(false) {
                moved.push((format!("{page}.{id}"), String::from("1")));
            }
        }
        if let Some(ms) = s.get_i64("trainer.save.clock_minute_ms") {
            if let Some(i) = CLOCK_PRESETS.iter().position(|&p| p.map(i64::from) == Some(ms)) {
                moved.push((String::from("world.clock_speed"), format!("{i}")));
            }
        }
        let relationship = s.get("trainer.save.relationship_mode").and_then(|m| match m.split_once(':') {
            Some(("lock", n)) => n.parse::<usize>().ok().filter(|n| (1..=RelationshipLevel::ALL.len()).contains(n)).map(|n| n + 1),
            Some(("floor", _)) => Some(1),
            _ => None,
        });
        if let Some(i) = relationship {
            moved.push((String::from("player.relationship"), format!("{i}")));
        }
        if let Some(n) = s.get_i64("trainer.save.criminal_lock").filter(|n| (1..=CriminalStatus::ALL.len() as i64).contains(n)) {
            moved.push((String::from("player.criminal"), format!("{n}")));
        }
    }
    if let Some(i) = s.get_i64("trainer.pocket_cash_cap").and_then(|c| POCKET_CAPS.iter().position(|&p| p == c)).filter(|&i| i > 0) {
        moved.push((String::from("money.pocket_cap"), format!("{i}")));
    }
    let mut migrated_exp = false;
    for (id, value) in &moved {
        let _ = s.set(&format!("remember.{id}"), value.as_str());
        if is_migrated_exp_key(id) {
            migrated_exp = true;
        }
        let page = id.split('.').next().unwrap_or_default();
        for (pk, path) in MIGRATED_PAGE_PATHS {
            let needed = pk == page || pk == "main" || (pk == "player" && page == "money");
            let nav = format!("nav.{pk}");
            if needed && s.get(&nav).is_none() {
                let _ = s.set(&nav, path);
            }
        }
    }
    if migrated_exp {
        let _ = s.set("menu.experimental", "1");
    }
    for k in old {
        let _ = s.remove(k);
    }
    let _ = s.save();
    viper::log!("trainer: moved {} saved setting(s) from the old Settings page into the menu's remembered values", moved.len());
}

/// The `vehicle` setting in `viper.toml`.
enum Choice {
    Hash(Model),
    Name(String),
}

/// A 64-bit model hash, as `0x...` or decimal.
fn parse_hash(v: &str) -> Option<Model> {
    let v = v.trim();
    match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(&hex.replace('_', ""), 16).ok(),
        None => v.parse::<u64>().ok(),
    }
    .map(Model::from_hash)
}

fn nearest_vehicle_model(g: &Game<'_>) -> Result<Model> {
    match g.nearest_vehicle(COPY_RADIUS_M) {
        Ok(v) => v.model(),
        Err(Error::NotFound) => CHEAT_TABLE
            .into_iter()
            .find(|&m| g.request_model(m).is_ok())
            .ok_or(Error::NotFound),
        Err(e) => Err(e),
    }
}

static NEVER_WANTED: AtomicBool = AtomicBool::new(false);

fn never_wanted_state() -> bool {
    NEVER_WANTED.load(Ordering::Relaxed)
}

fn set_never_wanted_state(on: bool) {
    NEVER_WANTED.store(on, Ordering::Relaxed);
}

/// A model's bounding box (`min`, `max`, in its own axes: x right, y forward, z up), from its
/// archetype (`+ARCH_BOX_MIN` / `+ARCH_BOX_MAX`, float4 each); `None` for an unknown model.
fn model_box(model: Model) -> Option<(Vec3, Vec3)> {
    const ARCH_BOX_MIN: usize = 0x30;
    const ARCH_BOX_MAX: usize = 0x40;
    let arch = viper::__private::rt::engine::archetype_ptr(model.hash());
    if arch == 0 {
        return None;
    }
    // SAFETY: the game's own archetype for the model, read only.
    let (min, max) = unsafe {
        let r = |o: usize| viper::__private::rt::engine::rd::<[f32; 4]>(arch + o);
        (r(ARCH_BOX_MIN), r(ARCH_BOX_MAX))
    };
    let (min, max) = (Vec3::new(min[0], min[1], min[2]), Vec3::new(max[0], max[1], max[2]));
    let sane = |v: Vec3| v.is_finite() && v.x.abs() < 200.0 && v.y.abs() < 200.0 && v.z.abs() < 200.0;
    (sane(min) && sane(max) && max.y > min.y).then_some((min, max))
}

/// Clear space kept between the player (or the car the player drives) and a spawned vehicle (m).
const SPAWN_CLEARANCE_M: f32 = 2.5;

/// Where a new vehicle of `model` goes, facing `heading`: straight ahead of the player, far enough
/// that its tail (its bounding box, so a jet's or a big plane's too) stays `SPAWN_CLEARANCE_M`
/// clear of the player, or of the nose of the car the player drives, and at least `min_ahead` out;
/// with its wheels on the ground there. As GTA V trainers do with `GET_MODEL_DIMENSIONS`.
fn spawn_spot(me: &viper::Player<'_>, model: Model, heading: f32, min_ahead: f32) -> Result<Vec3> {
    let here = me.position()?;
    let (back, below) = model_box(model).map_or((2.5, 0.0), |(min, _)| (-min.y.min(0.0), -min.z.min(0.0)));
    // The player's own extent forward: half a step on foot, the nose of their car when driving.
    let own = match me.vehicle()? {
        Some(car) => car.model().ok().and_then(model_box).map_or(3.0, |(_, max)| max.y.max(0.0)),
        None => 0.5,
    };
    let ahead = (own + SPAWN_CLEARANCE_M + back).max(min_ahead);
    let forward = viper::__private::rt::math::forward(heading);
    let mut at = here + forward * ahead;
    if let Some(z) = viper::__private::rt::engine::ground_z(Vec3::new(at.x, at.y, here.z + 3.0)) {
        if (here.z - z).abs() < 6.0 {
            at.z = z + below + 0.3;
        }
    }
    viper::log!("spawn spot for {model}: {ahead:.1} m ahead (tail {back:.1} m, own {own:.1} m), z {:.1}", at.z);
    Ok(at)
}

/// The first steps of every spawn: has the game build `model` ahead of the player, clear of them
/// ([`spawn_spot`]; at least `ahead_m`, or `ahead_driving_m` while driving) the way its own scripts do, so the vehicle has working lights
/// and can be entered, and waits until it is built. `spawned` gets its handle, `driving` whether the
/// player was driving.
pub(crate) fn request_ahead<'g, 'r>(
    seq: viper::Sequence<'g, 'r>,
    model: Model,
    ahead_m: f32,
    ahead_driving_m: f32,
    spawned: Rc<Cell<Option<ScriptHandle>>>,
    driving: Rc<Cell<bool>>,
) -> viper::Sequence<'g, 'r> {
    let request: Rc<Cell<Option<viper::VehicleRequest>>> = Rc::new(Cell::new(None));
    let request_in = Rc::clone(&request);
    seq.then(move |g| {
        let me = g.player()?;
        let is_driving = me.vehicle()?.is_some();
        driving.set(is_driving);
        let heading = me.heading()?;
        let at = spawn_spot(&me, model, heading, if is_driving { ahead_driving_m } else { ahead_m })?;
        request_in.set(Some(g.request_vehicle(model, at, heading)?));
        Ok(())
    })
    .require(viper::VEHICLE_REQUEST_TIMEOUT_MS + 1000, move |g| {
        let Some(r) = request.get() else { return true };
        match g.requested_vehicle(&r) {
            Ok(None) => false,
            Ok(Some(car)) => {
                spawned.set(car.entity().handle().ok());
                let parts = car.parts().map_or(0, |p| p.len());
                viper::log!("built {model} at {:#x}: lights component {}", car.address(), if parts > 0 { "yes" } else { "no" });
                true
            }
            Err(e) => {
                viper::log!("the game did not build {model}: {e:?}");
                request.set(None);
                true
            }
        }
    })
}

/// Multi-tick vehicle spawn: the game builds the vehicle, then physics settles for a few ticks
/// before alpha repair / engine-on / optional warp-in. Tracks the exact spawned vehicle by script
/// handle so nearby traffic is never mistaken for it.
fn spawn_vehicle(g: &Game<'_>, model: Model, warp: bool) -> Result<()> {
    let spawned: Rc<Cell<Option<ScriptHandle>>> = Rc::new(Cell::new(None));
    let spawned_in = Rc::clone(&spawned);
    let driving: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let seq = request_ahead(
        g.sequence("viper/spawn_vehicle"),
        model,
        SPAWN_DISTANCE_M,
        SPAWN_DISTANCE_DRIVING_M,
        Rc::clone(&spawned),
        Rc::clone(&driving),
    );
    seq.then(move |g| {
            let car = spawned_in.get().and_then(|h| g.vehicle_from_handle(h)).ok_or(Error::NotFound)?;
            let _ = car.reset_alpha();
            let _ = car.repair();
            let _ = car.unlock_no_key();
            let _ = car.set_engine_on(true, true, false);
            viper::log!("spawned {model}: waiting for physics before seating");
            Ok(())
        })
        .wait(400)
        .then(move |g| {
            let car = spawned
                .get()
                .and_then(|h| g.vehicle_from_handle(h))
                .ok_or(Error::NotFound)?;
            let _ = car.repair();
            let _ = car.flip_upright();
            let _ = car.reset_alpha();
            let _ = car.set_engine_on(true, true, false);
            let _ = car.unlock_no_key();
            // `enter` waits until the vehicle has settled in the world and never retries a failed
            // seat (issue #7); in a vehicle already, the new one is only placed.
            if warp && !driving.get() {
                g.player()?.enter(&car)?;
                let _ = g.notify(&TR.t("vehicles.ready_seated"));
            } else {
                let _ = g.notify(&TR.t("vehicles.ready"));
            }
            viper::log!("vehicle settled: alpha reset, repaired, engine on, warp={warp}");
            Ok(())
        })
        .start();
    Ok(())
}

/// A vehicle row for the pickers. Names in a script the menu's font lacks (the game in Chinese, say)
/// would show as boxes, so those show the model hash instead; the search finds it by its first digits
/// (issue #6).
fn veh_row(v: &VehicleModel) -> Row {
    let label = v.label();
    if menu::drawable(&label) {
        Row::action(label)
    } else {
        Row::action(format!("{:#018x}", v.model.hash()))
    }
}

/// A weapon row for the pickers, with its group: the weapon hash for a name the menu's font can't
/// draw, and no group then either (issue #6).
fn weap_row(w: &WeaponModel) -> Row {
    let label = w.label();
    let row = if menu::drawable(&label) { Row::action(label) } else { Row::action(format!("{:#010x}", w.weapon.hash())) };
    if menu::drawable(&w.group) {
        row.detail(w.group.clone())
    } else {
        row
    }
}

/// The story characters' ped models, for "Warp to / Control Nearby Character".
const STORY_CHARACTERS: [(&str, Model); 3] = [
    ("Jason", Model::from_hash(0xFBF1_DAE4_1545_B75D)),
    ("Lucia", Model::from_hash(0x6B13_B6B4_3F95_9856)),
    ("Mandy", Model::from_hash(0x9546_0BFD_B390_7738)),
];

fn story_name(model: Model) -> Option<&'static str> {
    STORY_CHARACTERS.iter().find(|&&(_, m)| m == model).map(|&(name, _)| name)
}

/// "Lucia (story)" for a story character, "Ped <model>" for anyone else.
fn character_name(p: &viper::Ped<'_>) -> String {
    let model = p.model().unwrap_or(Model::from_hash(0));
    match story_name(model) {
        Some(name) => TR.f("character.story", &[("name", name)]),
        None => TR.f("character.ped", &[("model", &format!("{model}"))]),
    }
}

/// Runs `f` on the vehicle the player is in.
fn with_vehicle<T>(g: &Game<'_>, f: impl FnOnce(&viper::Vehicle<'_>) -> Result<T>) -> Result<T> {
    let me = g.player()?;
    let v = me.vehicle()?.ok_or(Error::Refused("you're not in a vehicle"))?;
    f(&v)
}

/// The Vehicles page's one-press actions.
enum VehicleQuick {
    RepairWash,
    Flip,
    Boost,
}

fn vehicle_quick(g: &Game<'_>, action: VehicleQuick) -> Result<()> {
    with_vehicle(g, |car| match action {
        VehicleQuick::RepairWash => {
            let _ = car.repair();
            let _ = car.set_dirt(0.0);
            let _ = car.reset_alpha();
            let _ = g.notify(&TR.t("vehicles.repaired_washed"));
            Ok(())
        }
        VehicleQuick::Flip => {
            car.flip_upright()?;
            let _ = g.notify(&TR.t("vehicles.flipped"));
            Ok(())
        }
        VehicleQuick::Boost => {
            car.boost(BOOST_SPEED)?;
            let _ = g.notify(&TR.t("vehicles.boosted"));
            Ok(())
        }
    })
}

pub(crate) fn sqrt_f32(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    y = 0.5 * (y + x / y);
    y = 0.5 * (y + x / y);
    0.5 * (y + x / y)
}

/// Flings nearby traffic vehicles out of the player's driving path.
fn traffic_ram_tick(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let Some(my_car) = me.vehicle()? else {
        return Ok(());
    };
    let my_vel = my_car.velocity()?;
    let speed_sq = my_vel.x * my_vel.x + my_vel.y * my_vel.y;
    if speed_sq < 4.0 {
        // Below 2.0 m/s: don't ram parked cars while stationary.
        return Ok(());
    }
    let speed = sqrt_f32(speed_sq);
    let fx = my_vel.x / speed;
    let fy = my_vel.y / speed;
    let rx = fy;
    let ry = -fx;
    let look_range = (7.0 + speed * 0.25).min(14.0);
    let my_pos = my_car.position()?;
    let my_handle = my_car.handle().ok();

    let mut hit_any = false;
    for other in g.nearby_vehicles(look_range + 4.0)? {
        if my_handle.is_some() && other.handle().ok() == my_handle {
            continue;
        }
        let Ok(opos) = other.position() else {
            continue;
        };
        let dx = opos.x - my_pos.x;
        let dy = opos.y - my_pos.y;
        let dz = opos.z - my_pos.z;
        if dz * dz > 25.0 {
            continue;
        }
        let fwd = dx * fx + dy * fy;
        if fwd < -2.5 || fwd > look_range {
            continue;
        }
        let side = dx * rx + dy * ry;
        if side.abs() > 3.0 {
            continue;
        }
        let side_sign = if side >= 0.0 { 1.0 } else { -1.0 };
        let fling = Vec3::new(
            my_vel.x + fx * 15.0 + rx * (side_sign * 10.5),
            my_vel.y + fy * 15.0 + ry * (side_sign * 10.5),
            8.0,
        );
        if other.set_velocity(fling).is_ok() {
            hit_any = true;
        }
    }
    if hit_any {
        let _ = my_car.set_velocity(my_vel);
    }
    Ok(())
}

/// Keeps the player's current vehicle permanently repaired and spotless.
fn auto_repair_clean_tick(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let Some(car) = me.vehicle()? else {
        return Ok(());
    };
    let _ = car.repair();
    let _ = car.set_dirt(0.0);
    let _ = car.reset_alpha();
    Ok(())
}

/// More Power: every tick the player's vehicle gets [`POWER_MULTIPLIER`] times the engine pull
/// (the game drops it after each frame), and each vehicle they get into has its top speed raised by
/// [`POWER_PERCENT`] once.
///
/// Evidence: SET_VEHICLE_CHEAT_POWER_INCREASE and MODIFY_VEHICLE_TOP_SPEED. Verified 2026-12-12,
/// headless A/B on the airport runway, full throttle for 18 s: 57.3 m/s peak and 724 m, against
/// 47.0 m/s and 641 m with the old once-only top speed and 35.1 m/s and 544 m stock.
fn start_power_task(g: &Game<'_>) -> TaskId {
    let mut boosted: Option<ScriptHandle> = None;
    g.every(1, move |g| {
        let me = g.player()?;
        let Some(car) = me.vehicle()? else {
            return Ok(viper::Flow::Continue);
        };
        let _ = car.set_cheat_power(POWER_MULTIPLIER);
        let h = car.entity().handle().ok();
        if h != boosted && car.set_power_percent(POWER_PERCENT).is_ok() {
            boosted = h;
        }
        Ok(viper::Flow::Continue)
    })
}

/// Smooth 3D vehicle flight (keyboard & controller):
/// Accelerate/Brake flies along camera look direction, Steer strafes, Handbrake/Jump ascends,
/// Duck descends, Sprint boosts, and releasing inputs hovers level in mid-air.
fn vehicle_flight_tick(g: &Game<'_>) -> Result<()> {
    use viper::controls::{self, Control};
    const VEH_BRAKE: Control = Control::named("INPUT_VEH_BRAKE");
    const VEH_MOVE_LR: Control = Control::named("INPUT_VEH_MOVE_LR");
    const VEH_HANDBRAKE: Control = Control::named("INPUT_VEH_HANDBRAKE");
    const VEH_DUCK: Control = Control::named("INPUT_VEH_DUCK");

    let me = g.player()?;
    let Some(car) = me.vehicle()? else {
        return Ok(());
    };
    let cam = g.gameplay_camera();
    let fwd = viper::camera::direction(cam.rotation);
    let horiz_len = sqrt_f32(fwd.x * fwd.x + fwd.y * fwd.y);
    let (rx, ry) = if horiz_len > 0.001 {
        (fwd.y / horiz_len, -fwd.x / horiz_len)
    } else {
        (1.0, 0.0)
    };

    let accel = controls::value(g, controls::VEH_ACCELERATE).max(0.0);
    let brake = controls::value(g, VEH_BRAKE).max(0.0);
    let throttle = accel - brake;
    let strafe = controls::value(g, VEH_MOVE_LR);
    let ascend = if controls::pressed(g, VEH_HANDBRAKE) || controls::pressed(g, controls::JUMP) {
        1.0
    } else {
        0.0
    };
    let descend = if controls::pressed(g, VEH_DUCK) || controls::pressed(g, controls::DUCK) {
        1.0
    } else {
        0.0
    };
    let speed = if controls::pressed(g, controls::SPRINT) { 55.0 } else { 26.0 };
    let strafe_speed = if controls::pressed(g, controls::SPRINT) { 30.0 } else { 18.0 };
    let vert_speed = if controls::pressed(g, controls::SPRINT) { 30.0 } else { 18.0 };

    // Counteract gravity (~9.8 m/s^2 over a 16-33ms physics step) so the vehicle hovers smoothly.
    let vel = Vec3::new(
        fwd.x * throttle * speed + rx * strafe * strafe_speed,
        fwd.y * throttle * speed + ry * strafe * strafe_speed,
        fwd.z * throttle * speed + (ascend - descend) * vert_speed + 0.35,
    );
    let _ = car.set_heading(cam.rotation.yaw);
    let _ = car.set_velocity(vel);
    Ok(())
}

fn delete_current_vehicle(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let Some(car) = me.vehicle()? else {
        let car = g.nearest_vehicle(8.0).map_err(|_| Error::Refused("not in or near a vehicle"))?;
        car.delete()?;
        let _ = g.notify(&TR.t("vehicles.nearest_deleted"));
        return Ok(());
    };
    let handle = car.handle()?;
    // `Vehicle::delete` refuses while the player occupies a seat (`VEHICLE_NONRANDOM_OCCUPANT`);
    // warp out immediately (`ECF_WARP_PED`), falling back to normal exit if still seated, then
    // delete as soon as the player is out of the seat.
    let _ = me.leave_vehicle_warp(&car);
    g.after(600, move |g| {
        if let Some(v) = g.vehicle_from_handle(handle) {
            if let Ok(p) = g.player() {
                if p.vehicle().ok().flatten().map(|c| c.address()) == Some(v.address()) {
                    let _ = p.leave_vehicle(&v);
                }
            }
        }
        Ok(())
    });
    g.when(
        5000,
        move |g| {
            let Some(v) = g.vehicle_from_handle(handle) else {
                return true;
            };
            g.player().ok().and_then(|p| p.vehicle().ok().flatten().map(|c| c.address())) != Some(v.address())
        },
        move |g, exited| {
            let Some(_v) = g.vehicle_from_handle(handle) else {
                return Ok(());
            };
            if !exited {
                let _ = g.notify(&TR.t("vehicles.step_out"));
                return Ok(());
            }
            // Wait briefly after exit so the ped's exit task and camera let go of the vehicle
            // to the CVehicle before deleting it (prevents a same-tick use-after-free crash).
            g.after(500, move |g| {
                let Some(v) = g.vehicle_from_handle(handle) else {
                    return Ok(());
                };
                if g.player().ok().and_then(|p| p.vehicle().ok().flatten().map(|c| c.address())) == Some(v.address()) {
                    let _ = g.notify(&TR.t("vehicles.step_out"));
                    return Ok(());
                }
                match v.delete() {
                    Ok(()) => {
                        let _ = g.notify(&TR.t("vehicles.deleted"));
                    }
                    Err(e) => {
                        viper::log!("delete vehicle failed: {e}");
                        let _ = g.notify(&TR.f("vehicles.delete_failed", &[("reason", &error_text(&e))]));
                    }
                }
                Ok(())
            });
            Ok(())
        },
    );
    Ok(())
}

/// Give ONE specific weapon and equip it with `ammo` rounds. Lifts the per-kind carry limit
/// first, then waits briefly for the async inventory add to land before drawing it into hand.
fn equip_weapon(g: &Game<'_>, weapon: Weapon, label: String, ammo: u32) -> Result<()> {
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        return Err(Error::Refused("get out of the vehicle first"));
    }
    let _ = me.set_weapon_slot_limit(false);
    if me.has_weapon(weapon).unwrap_or(false) {
        me.select_weapon(weapon)?;
        let _ = me.fill_clip(weapon);
        let _ = g.notify(&TR.f("weapons.equipped", &[("weapon", &label)]));
        return Ok(());
    }
    g.after(0, move |g| {
        let me = g.player()?;
        let _ = me.set_weapon_slot_limit(false);
        if !me.can_take_weapon(weapon).unwrap_or(true) {
            if me.weapon_in_hand().unwrap_or(None).is_some() {
                let _ = me.drop_weapon();
            }
        }
        me.give_weapon(weapon, ammo)?;
        // Inventory item insertion is asynchronous (1-3 frames); draw once it appears.
        if me.has_weapon(weapon).unwrap_or(false) {
            let _ = me.select_weapon(weapon);
            let _ = me.fill_clip(weapon);
            let _ = g.notify(&TR.n("weapons.equipped_rounds", ammo.into(), &[("weapon", &label)]));
        } else {
            schedule_draw_weapon(g, weapon, label.clone(), ammo, 6);
        }
        Ok(())
    });
    Ok(())
}

fn schedule_draw_weapon(g: &Game<'_>, weapon: Weapon, label: String, ammo: u32, tries_left: u8) {
    g.after(150, move |g| {
        let me = g.player()?;
        if me.has_weapon(weapon).unwrap_or(false) {
            let _ = me.select_weapon(weapon);
            let _ = me.fill_clip(weapon);
            let _ = g.notify(&TR.n("weapons.equipped_rounds", ammo.into(), &[("weapon", &label)]));
        } else if tries_left > 1 {
            schedule_draw_weapon(g, weapon, label.clone(), ammo, tries_left - 1);
        } else {
            let _ = g.notify(&TR.n("weapons.gave_rounds", ammo.into(), &[("weapon", &label)]));
        }
        Ok(())
    });
}

/// Everyone Ignores Player: only the player's own flags (everyone and the police ignore them, no
/// wanted level). Nobody else's relationship group or relationships are touched.
///
/// Evidence: SET_EVERYONE_IGNORE_PLAYER via [`viper::Player::set_ignored_by_everyone`]. Verified
/// 2026-12-12, headless A/B: with the old tick (which also moved peds and rewrote every group's
/// relationship to the player) 29 of 29 peds within 100 m ended up in the player's group after 6 s
/// (0 of 31 before); with this one, 0 of 15 before and after.
fn everyone_ignores_tick(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let _ = me.set_ignored_by_everyone(true);
    let _ = me.set_ignored_by_police(true);
    let _ = me.clear_wanted_level();
    Ok(())
}

/// Remove all carried weapons (verified `Ped::remove_all_weapons`).
fn clear_weapons(g: &Game<'_>) -> Result<()> {
    let removed = g.player()?.remove_all_weapons()?;
    let _ = g.notify(&TR.n("weapons.dropped", removed as u64, &[]));
    Ok(())
}

fn refill_ammo(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    for w in g.weapons() {
        if me.has_weapon(w.weapon).unwrap_or(false) {
            let max = me.max_ammo(w.weapon).unwrap_or(MENU_AMMO);
            let _ = me.set_ammo(w.weapon, max.max(MENU_AMMO));
            let _ = me.fill_clip(w.weapon);
        }
    }
    let _ = g.notify(&TR.t("weapons.refilled"));
    Ok(())
}

/// Returns true if `needle` appears in `haystack` bounded by non-alphanumeric characters
/// (or start/end of string). Prevents false positives like `"bat"` matching `"combat"` or
/// `"super"` matching `"supervolito"`.
fn has_word(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || !hb[abs - 1].is_ascii_alphanumeric();
        let right = abs + nb.len();
        let right_ok = right == hb.len() || !hb[right].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn any_substr(s: &str, needles: &[&str]) -> bool {
    needles.iter().any(|k| s.contains(k))
}

fn any_word(s: &str, words: &[&str]) -> bool {
    words.iter().any(|w| has_word(s, w))
}

fn weapon_group_index(group: &str, name: &str) -> usize {
    let g = group.to_ascii_lowercase();
    if g.contains("melee") || g.contains("unarmed") {
        return 1;
    } else if g.contains("pistol") || g.contains("handgun") || g.contains("revolver") || g.contains("stun") {
        return 2;
    } else if g.contains("smg") || g.contains("submachine") {
        return 3;
    } else if g.contains("shotgun") {
        return 4;
    } else if g.contains("rifle") || g.contains("carbine") {
        return 5;
    } else if g.contains("sniper") {
        return 6;
    } else if g.contains("heavy") || g.contains("launcher") || g.contains("machine") {
        return 7;
    } else if g.contains("throw") || g.contains("grenade") {
        return 8;
    }

    let n = name.to_ascii_lowercase();

    // Check firearms/explosives before generic melee words so "Combat ..." / "Battle ..."
    // never misclassify into Melee. Includes both GTA VI weapon model names and generic names.
    if any_substr(&n, &[
        "sniper", "marksman", "bolt-action", "bolt action", "precision rifle", "barrett",
        "dragunov", "kar98", "mosin", "hunting rifle", "anti-materiel", "anti-material",
        ".50 cal", "50 cal", ".308",
        // GTA VI sniper models
        "ff-50", "ff50", "ff-sr", "ffsr", "laird 350", "laird", "sm-69", "sm69",
        "sms-01", "sms01", "w-22", "w22",
    ]) || any_word(&n, &["dmr", "awp", "awm", "svd", "m24", "m40", "m82"]) {
        6 // Snipers
    } else if any_substr(&n, &[
        "shotgun", "sawn-off", "sawed-off", "sawnoff", "sawedoff", "double barrel",
        "double-barrel", "mossberg", "benelli", "remington 870", "aa-12", "aa12", "saiga",
        "musket", "blunderbuss", "12 gauge", "12-gauge", "buckshot", "trench gun", "coach gun",
        // GTA VI shotgun models
        "az1200", "comshot", "drifter", "gorse 425", "gorse", "shrewsbury hobo",
        "kvga-12", "kvga", "longshot", "moreland 850", "moreland", "shortstraw",
        "super400", "verro",
    ]) || any_word(&n, &["pump", "spas", "12g", "striker", "hobo"]) {
        4 // Shotguns
    } else if any_substr(&n, &[
        "smg", "submachine", "machine pistol", "mac-10", "mac10", "mac-11", "mac11",
        "tec-9", "tec9", "skorpion", "scorpion", "thompson", "tommy", "gusenberg",
        "kriss", "vector", "pp-19", "bizon", "micro", "combat pdw", "tactical smg",
        // GTA VI SMG models
        "deever tech", "dw-9", "dw9", "pd-90", "pd90", "type 9", "zhang wu",
        "vatra", "vf5c", "vf5", "w-10", "w10",
    ]) || any_word(&n, &["uzi", "mp5", "mp7", "mp9", "mp40", "pdw", "p90", "ump", "sten", "sterling", "dsg"]) {
        3 // SMGs
    } else if any_substr(&n, &[
        "rpg", "rocket", "launcher", "minigun", "railgun", "machine gun", "machinegun",
        "flamethrower", "widowmaker", "hellbringer", "homing", "firework", "bazooka",
        "mortar", "cannon", "gatling", "harpoon", "speargun", "heavy mg",
    ]) || any_word(&n, &["lmg", "mg", "m249", "m60", "pkm", "emp"]) {
        7 // Heavy
    } else if any_substr(&n, &[
        "rifle", "carbine", "assault", "ak-47", "ak47", "ak-74", "ak74", "akm", "ar-15",
        "ar15", "ar-10", "ar10", "bullpup", "kalashnikov", "garand", "varmint",
        "repeater", "lever action", "lever-action", "el strickler", "battle rifle",
        // GTA VI assault rifle models
        "duke arms 556", "heathen", "kozlov hind", "kz-59", "kz59", "vf-g1", "vfg1",
    ]) || any_word(&n, &["ak", "m4", "m4a1", "m16", "m14", "scar", "aug", "famas", "g36", "galil", "fal", "hk416", "sks", "fra", "hind", "556"]) {
        5 // Assault Rifles
    } else if any_substr(&n, &[
        "pistol", "revolver", "handgun", "sidearm", "glock", "deagle", "desert eagle",
        "magnum", "beretta", "1911", "walther", "luger", "makarov", "derringer", "colt",
        "stun gun", "stungun", "taser", "flare gun", "flaregun", "atomizer", "perico",
        "navy", "ceramic", "double-action", "wm 29",
        // GTA VI pistol / revolver / stun models
        "duke arms 1922", "akulus", "schlamm drx", "es18", "es9", "k17", "kalinga",
        "morgan", "shocker", "wcr1",
    ]) || any_word(&n, &["9mm", ".45", ".38", ".357", ".44", "sns", "1922", "drx"]) {
        2 // Pistols
    } else if any_substr(&n, &[
        "grenade", "molotov", "sticky", "proximity", "smoke", "tear gas", "teargas",
        "bz gas", "flare", "pipe bomb", "pipebomb", "brick", "snowball", "baseball",
        "jerry", "gas can", "petrol", "extinguisher", "throw", "dynamite", "satchel",
        "flashbang", "concussion", "decoy", "explosive", "detonator", "canister",
        "acid", "fertilizer", "hazard", "mine",
    ]) || any_word(&n, &["c4", "bz", "bomb", "ball"]) {
        8 // Throwables
    } else if any_substr(&n, &[
        "knife", "crowbar", "hammer", "machete", "wrench", "hatchet", "golf", "pool cue",
        "bottle", "knuckle", "brass", "switchblade", "dagger", "nightstick", "baton",
        "flashlight", "shovel", "spade", "chainsaw", "sword", "katana", "cleaver",
        "pickaxe", "sledge", "cane", "paddle", "pitchfork", "scythe", "sickle",
        "trowel", "screwdriver", "chisel", "scissors", "shears", "skillet", "frying",
        "guitar", "broom", "cattle prod", "whip", "unarmed", "melee", "fists",
        "bolt cutter", "stiletto", "kukri", "tomahawk", "truncheon", "shiv", "shank",
        "battle axe", "stone axe",
    ]) || any_word(&n, &["bat", "axe", "club", "cue", "oar", "rake", "hoe", "pan", "mop", "spear", "blade", "stick", "plank", "chain"]) {
        1 // Melee
    } else {
        9 // Other
    }
}

/// Categorizes every drivable vehicle from the game's full vehicle model table.
/// Only obvious novelty props (flamingo floats, cones, signs, etc.) are excluded;
/// everything else is shown in its category AND under "All Vehicles".
///
/// Category indices match [`VEH_GROUPS`]:
///   1: Sports, 2: Muscle, 3: Super, 4: Sedans & Coupes, 5: SUVs & Off-Road,
///   6: Motorcycles, 7: Bicycles & ATVs, 8: Boats, 9: Aircraft,
///   10: Emergency & Military, 11: Trucks & Utility, 12: Other.
fn vehicle_category(label: &str) -> Option<usize> {
    let n = label.to_ascii_lowercase();
    const NOT_VEHICLES: [&str; 14] = [
        "flamingo", "float", "balloon", "cone", "crate", "barrel", "bench", "umbrella",
        "traffic light", "sign", "dummy", "prop", "shell", "statue",
    ];
    if NOT_VEHICLES.iter().any(|b| has_word(&n, b)) {
        return None;
    }

    // 1. Aircraft (checked BEFORE Super so "Buckingham Supervolito" lands here, not Super!)
    if any_substr(&n, &[
        "supervolito", "volatus", "havok", "frogger", "maverick", "buzzard", "valkyrie",
        "savage", "annihilator", "skylift", "cargobob", "akula", "hunter", "sparrow",
        "seasparrow", "conada", "hydra", "lazer", "besra", "vestra", "shamal", "luxor",
        "nimbus", "miljet", "velum", "mammatus", "duster", "mallard", "dodo", "cuban",
        "titan", "cargoplane", "blimp", "seabreeze", "alpha-z1", "howard", "mogul",
        "nokota", "pyro", "rogue", "starling", "tula", "ultralight", "molotok",
        "bombushka", "volatol", "avenger", "strikeforce", "alkonost", "raiju",
        "streamer216", "helicopter", "aircraft", "airplane", "seaplane", "biplane",
        "airship", "glider", "buckingham",
    ]) || any_word(&n, &["plane", "heli", "jet", "swift"]) {
        return Some(9); // Aircraft
    }

    // 2. Emergency & Military (checked BEFORE Sedans/Muscle/Trucks so Police/FIB/Fire land here)
    if any_substr(&n, &[
        "police", "sheriff", "fire truck", "firetruck", "ambulance", "lifeguard",
        "swat", "park ranger", "prison", "pbus", "barracks", "crusader", "rhino",
        "khanjali", "scarab", "chernobog", "half-track", "halftrack", "vetir",
        "squaddie", "insurgent", "menacer", "nightshark", "barrage", "coast guard",
        "coastguard", "interceptor", "unmarked", "patrol", "military", "riot", "rcv",
        "paramedic", "ems",
    ]) || any_word(&n, &["fbi", "fib", "apc", "tank", "fire"]) {
        return Some(10); // Emergency & Military
    }

    // 3. Boats & Watercraft
    if any_substr(&n, &[
        "boat", "seashark", "speeder", "dinghy", "jetmax", "marquis", "squalo",
        "suntrap", "tropic", "yacht", "submersible", "longfin", "kurtz", "kosatka",
        "avisa", "kraken", "predator", "airboat", "fanboat", "hovercraft", "pontoon",
        "catamaran", "ferry", "barge", "trawler", "kayak", "canoe", "jetski", "jet ski",
        "waverunner", "skiff", "toro", "tug", "vessel", "ship", "nagasaki tao",
    ]) || any_word(&n, &["sub", "sea", "dock", "tao"]) {
        return Some(8); // Boats
    }

    // 4. Bicycles & ATVs
    if any_substr(&n, &[
        "bicycle", "tri-cycles", "whippet", "endurex", "fixter", "inductor", "scorcher",
        "cruiser", "quad", "blazer", "verus", "stryder", "four-wheeler", "4-wheeler",
    ]) || any_word(&n, &["bmx", "atv"]) {
        return Some(7); // Bicycles & ATVs
    }

    // 5. Motorcycles
    if any_substr(&n, &[
        "motorcycle", "motorbike", "chopper", "bati", "sanchez", "faggio", "hakuchou",
        "akuma", "pcj", "nrg", "daemon", "hexer", "bagger", "sovereign", "wolfsbane",
        "zombie", "nightblade", "avarus", "sanctus", "chimera", "gargoyle", "cliffhanger",
        "bf400", "enduro", "esskey", "diabolus", "vortex", "defiler", "manchez",
        "carbon rs", "double-t", "double t", "ruffian", "vader", "nemesis", "thrust",
        "vindicator", "lectro", "innovation", "shinobi", "reever", "powersurge",
        "shotaro", "oppressor", "western", "shitzu", "nagasaki", "principe", "maibatsu manchez",
        "dirtbike", "dirt bike", "scooter", "moped",
    ]) || any_word(&n, &["bike", "lcc", "fcr", "moto"]) {
        return Some(6); // Motorcycles
    }

    // 6. Trucks, Vans, Buses, Trains & Utility
    if any_substr(&n, &[
        "truck", "hauler", "phantom", "packer", "mule", "benson", "pounder", "flatbed",
        "towtruck", "tow truck", "tractor", "forklift", "bulldozer", "dozer", "cutter",
        "dump", "handler", "mixer", "rubble", "tiptruck", "trash", "boxville", "burrito",
        "rumpo", "pony", "speedo", "camper", "journey", "minivan", "paradise", "surfer",
        "youga", "biff", "stockade", "cerberus", "terrorbyte", "brickade", "coach",
        "airbus", "shuttle", "tourbus", "rental", "caddy", "mower", "airtug", "ripley",
        "scrap", "utility", "trailer", "train", "freight", "metro", "tram", "cablecar",
        "jobuilt", "brute", "delivery", "cargo", "tanker", "crane", "excavator",
    ]) || any_word(&n, &["van", "bus", "tow", "mtl", "hvy"]) {
        return Some(11); // Trucks & Utility
    }

    // 7. Super
    if any_substr(&n, &[
        "supercar", "hypercar", "adder", "autarch", "banshee 900r", "bullet", "champion",
        "cheetah", "cyclone", "deveste", "emerus", "entity", "furia", "ignus", "infernus",
        "itali gtb", "krieger", "lm87", "nero", "osiris", "penetrator", "pfister 811",
        "re-7b", "reaper", "s80rr", "scramjet", "taipan", "tempesta", "tezeract", "thrax",
        "tigon", "torero xo", "turismo", "tyrant", "tyrus", "vacca", "vagner", "vigilante",
        "virtue", "visione", "voltic", "xa-21", "zeno", "zentorno", "zorrusso",
        "pipistrello", "overflod", "truffade", "progen",
    ]) || any_word(&n, &["fmj", "gp1", "sc1", "t20", "hyper"]) {
        return Some(3); // Super
    }

    // 8. Muscle
    if any_substr(&n, &[
        "muscle", "blade", "brigham", "broadway", "buccaneer", "chino", "clique",
        "coquette blackfin", "deviant", "dominator", "dukes", "ellie", "eudora",
        "faction", "gauntlet", "greenwood", "hermes", "hotknife", "hustler", "impaler",
        "imperator", "lurcher", "moonbeam", "nightshade", "peyote", "phoenix", "picador",
        "rat-loader", "ratloader", "rat-truck", "ruiner", "sabre", "slamvan", "stallion",
        "tahoma", "tampa", "tulip", "vamos", "vigero", "virgo", "voodoo", "yosemite",
        "hellfire", "beater", "hotrod", "hot rod", "lowrider",
    ]) {
        return Some(2); // Muscle
    }

    // 9. Sports & Sports Classics
    if any_substr(&n, &[
        "sport", "ninef", "alpha", "banshee", "bestia", "buffalo", "calico",
        "carbonizzare", "comet", "coquette", "corsita", "cypher", "drafter", "elegy",
        "euros", "feltzer", "flash", "furore", "fusilade", "futo", "gb200", "growler",
        "hotring", "imorgon", "itali", "jester", "jugular", "khamelion", "komoda",
        "kuruma", "locust", "lynx", "massacro", "neon", "omnis", "panthere", "paragon",
        "pariah", "penumbra", "r300", "raiden", "rapid", "raptor", "remus", "revolter",
        "rt3000", "ruston", "schlagen", "schwartzer", "seven-70", "specter", "streiter",
        "sugoi", "sultan", "surano", "tropos", "vectre", "verlierer", "v-str", "zr350",
        "coureuse", "stinger", "monstrociti", "monroe", "z-type", "casco", "mamba",
        "btype", "roosevelt", "franken", "tornado", "manana", "pigalle", "gt500",
        "savestra", "viseris", "torero", "ardent", "stromberg", "deluxo", "swinger",
        "nebula", "dynasty", "retinue", "michelli", "cheburek", "fagaloa", "jb 700",
        "niobe", "turbo", "grotti", "pegassi", "pfister", "dewbauchee", "ocelot",
        "lampadati", "annis", "karin", "dinka",
    ]) || any_word(&n, &["gt", "9f", "neo"]) {
        return Some(1); // Sports
    }

    // 10. SUVs & Off-Road (includes pickups)
    if any_substr(&n, &[
        "offroad", "off-road", "aleutian", "astron", "baller", "bj xl", "beejay",
        "cavalcade", "contender", "dorado", "dubsta", "fq 2", "granger", "gresley",
        "habanero", "huntley", "iwagen", "jubilee", "landstalker", "mesa", "novak",
        "patriot", "radi", "radius", "rebla", "rocoto", "seminole", "serrano", "toros",
        "vivanite", "bifta", "bodhi", "brawler", "bruiser", "brutus", "caracara",
        "draugur", "dune", "everon", "freecrawler", "hellion", "injection", "kalahari",
        "kamacho", "l35", "marshall", "monster", "outlaw", "rancher", "rebel", "riata",
        "sandking", "sasquatch", "technical", "trophy", "vagrant", "winky", "bison",
        "bobcat", "sadler", "walton", "pickup", "4x4", "jeep", "buggy", "crawler",
        "canis", "gallivanter", "mammoth", "fathom",
    ]) || any_word(&n, &["suv", "xls"]) {
        return Some(5); // SUVs & Off-Road
    }

    // 11. Sedans, Coupes & Compacts
    if any_substr(&n, &[
        "sedan", "coupe", "compact", "limo", "taxi", "asea", "asterope", "cinquemila",
        "cognoscenti", "deity", "emperor", "fugitive", "glendale", "ingot", "intruder",
        "premier", "primo", "regina", "rhinehart", "romero", "schafter", "stafford",
        "stanier", "stratum", "stretch", "super diamond", "superd", "surge", "tailgater",
        "warrener", "washington", "exemplar", "f620", "felon", "fr36", "jackal",
        "kanjo", "oracle", "postlude", "previon", "sentinel", "windsor", "zion",
        "asbo", "brioso", "dilettante", "issi", "panto", "prairie", "rhapsody", "weevil",
        "blista", "cab", "albany", "benefactor", "bollokan", "cheval", "classique",
        "declasse", "dundreary", "emperor", "enus", "hijak", "imponte", "invetero",
        "obey", "ubermacht", "vapid", "vulcar", "weeny", "zirconium", "hatchback",
        "wagon", "convertible",
    ]) || any_word(&n, &["club"]) {
        return Some(4); // Sedans & Coupes
    }

    Some(12) // Other (never hide real vehicles!)
}

fn is_drivable_vehicle(label: &str) -> bool {
    vehicle_category(label).is_some()
}

fn vehicle_group_index(label: &str) -> usize {
    vehicle_category(label).unwrap_or(12)
}

/// Multi-tick, failure-safe character switch. The player is never left invisible:
/// the model must be loaded before the switch, alpha is reset after, and a failed
/// load aborts the sequence without touching the current ped.
pub(crate) fn switch_character(g: &Game<'_>, model: Model, name: String) -> Result<()> {
    let first = name.clone();
    g.sequence("viper/character")
        .require(MODEL_WAIT_MS, move |g| match g.request_model(model) {
            Ok(loaded) => loaded,
            Err(e) => {
                viper::log!("character {model}: cannot request ({e:?}); aborting");
                false
            }
        })
        .then(move |g| {
            // Do NOT touch alpha here: any handle captured before this point is the
            // stale pre-switch ped. The swap itself is verified by set_player_model.
            g.set_player_model(model)?;
            viper::log!("character: switched to {first} ({model}); waiting a tick for PLAYER_PED_ID");
            Ok(())
        })
        .wait(300)
        .then(move |g| {
            // Re-resolve the authoritative PLAYER_PED_ID on a LATER hook call, then
            // verify identity before applying visibility fixes to the new ped only.
            let handle = commands::player_ped(g);
            let me = g
                .ped_from_handle(handle)
                .ok_or(Error::Refused("PLAYER_PED_ID did not resolve the new ped"))?;
            if !me.is_alive() {
                return Err(Error::Refused("new player ped is not alive"));
            }
            if me.model()? != model {
                return Err(Error::Refused("PLAYER_PED_ID still points at the previous ped"));
            }
            let alpha = me.alpha()?;
            if alpha != 255 {
                me.reset_alpha()?;
                viper::log!("character: reset alpha {alpha} -> 255 on the new ped");
            }
            g.release_model(model);
            let _ = g.notify(&TR.f("character.playing_as", &[("name", &name)]));
            viper::log!("character: visible check ok for {name} ({model})");
            Ok(())
        })
        .start();
    Ok(())
}

/// Safe alternative for unverified model hashes: copy the model of a ped that is
/// already rendered near the player, so it is known-visible in this build.
fn switch_to_nearest_visible(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let here = me.position()?;
    let model = g
        .peds_near(here, 60.0)
        .into_iter()
        .find_map(|p| p.model().ok().filter(|m| *m != me.model().unwrap_or(Model::from_hash(0))))
        .ok_or(Error::NotFound)?;
    switch_character(g, model, TR.t("character.nearest_visible_name"))
}

/// Whether the player may take control of `ped`: only the world's own ambient people
/// ([`viper::Entity::is_ambient`]: population types 1 to 5, no script owner). Mission and script
/// characters are left alone: becoming one can break the scene that owns it.
///
/// Evidence: the population type read of [`viper::Entity::is_ambient`]. Verified 2026-12-12,
/// headless: 42 of the 42 peds within 120 m of the Key Lento house passed, and taking over the
/// nearest one worked (the player became that ped, alive, 5 s later).
fn is_controllable(ped: &viper::Ped<'_>) -> bool {
    ped.entity().is_ambient().unwrap_or(false)
}

fn waypoint_teleport(g: &Game<'_>) -> Result<()> {
    let (x, y) = g.waypoint().ok_or(Error::Refused("no waypoint on the map"))?;
    land_with_notice(g, Vec3::new(x, y, 0.0), None, TR.t("teleport.waypoint_done"))
}

pub(crate) fn teleport_to(g: &Game<'_>, at: Vec3, label: &str) -> Result<()> {
    land_with_notice(g, at, Some(at.z), TR.f("teleport.done", &[("place", label)]))
}

/// Teleports the player (with their vehicle) to `at`: onto the ground there, or to the exact spot
/// `exact` height, invincible meanwhile, and shows `done` once they have landed.
fn land_with_notice(g: &Game<'_>, at: Vec3, exact: Option<f32>, done: String) -> Result<()> {
    g.request_collision_at(Vec3::new(at.x, at.y, exact.unwrap_or(0.0)))?;
    g.set_streaming_focus(Some(at), 12_000)?;
    let me = g.player()?;
    let was_invincible = me.is_invincible().unwrap_or(false);
    if !was_invincible {
        let _ = me.set_invincible(true);
    }
    match exact {
        Some(z) => me.teleport_to_spot(Vec3::new(at.x, at.y, z))?,
        None => me.teleport_to_ground(at.x, at.y)?,
    }
    g.every(250, move |g| {
        let Some(outcome) = g.teleport_outcome() else {
            return Ok(viper::Flow::Continue);
        };
        let me = g.player()?;
        if !was_invincible {
            let _ = me.set_invincible(false);
        }
        let _ = me.reset_alpha();
        let _ = g.set_streaming_focus(None, 0);
        let _ = g.notify(&match outcome {
            viper::TeleportOutcome::Landed { .. } => done.clone(),
            _ => TR.t("teleport.returned"),
        });
        Ok(viper::Flow::Stop)
    });
    Ok(())
}

fn slot_key(index: usize) -> String {
    format!("trainer.spot.{}", index + 1)
}

fn slot_rows(g: &Game<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    for i in 0..8 {
        let slot = format!("{}", i + 1);
        let label = match g.store().get_vec3(&slot_key(i)) {
            Some(p) => TR.f("teleport.slot_saved", &[("slot", &slot), ("x", &coord(p.x)), ("y", &coord(p.y)), ("z", &coord(p.z))]),
            None => TR.f("teleport.slot_empty", &[("slot", &slot)]),
        };
        rows.push(Row::submenu(label).id(SLOT_IDS[i]));
    }
    rows
}

fn veh_slot_hash_key(index: usize) -> String {
    format!("trainer.veh.{}.hash", index + 1)
}

fn veh_slot_name_key(index: usize) -> String {
    format!("trainer.veh.{}.name", index + 1)
}

fn veh_slot_get_hash(g: &Game<'_>, index: usize) -> Option<u64> {
    g.store()
        .get(&veh_slot_hash_key(index))
        .and_then(|s| s.parse::<u64>().ok())
}

fn veh_slot_rows(g: &Game<'_>) -> Vec<Row> {
    let mut rows = Vec::new();
    for i in 0..8 {
        let slot = format!("{}", i + 1);
        let label = match veh_slot_get_hash(g, i) {
            Some(h) => {
                let name = g.store().get(&veh_slot_name_key(i)).unwrap_or_else(|| format!("0x{h:016X}"));
                TR.f("garage.row_saved", &[("slot", &slot), ("name", &name)])
            }
            None => TR.f("garage.row_empty", &[("slot", &slot)]),
        };
        rows.push(Row::submenu(label).id(SLOT_IDS[i]));
    }
    rows
}

fn inspect(g: &Game<'_>) -> Result<()> {
    let here = g.player()?.position()?;
    let mut peds = g.peds_near(here, INSPECT_RADIUS);
    let mut cars: Vec<_> = g
        .vehicles()
        .into_iter()
        .filter(|v| v.position().map_or(false, |p| p.distance(here) <= INSPECT_RADIUS))
        .collect();
    let mut objs = g.objects_near(here, INSPECT_RADIUS);
    peds.sort_by(|a, b| {
        let da = a.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        let db = b.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        da.total_cmp(&db)
    });
    cars.sort_by(|a, b| {
        let da = a.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        let db = b.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        da.total_cmp(&db)
    });
    objs.sort_by(|a, b| {
        let da = a.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        let db = b.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        da.total_cmp(&db)
    });
    viper::log!("inspect: {} peds, {} vehicles, {} objects within {:.0}m", peds.len(), cars.len(), objs.len(), INSPECT_RADIUS);
    for p in &peds {
        if let (Ok(m), Ok(pos)) = (p.model(), p.position()) {
            viper::log!("  ped  {:5.1}m  {m} ({:016X}) at {:?}", here.distance(pos), m.hash(), pos);
        }
    }
    for c in &cars {
        if let (Ok(m), Ok(pos)) = (c.model(), c.position()) {
            viper::log!("  car  {:5.1}m  {m} ({:016X}) at {:?}", here.distance(pos), m.hash(), pos);
        }
    }
    for o in &objs {
        if let (Ok(m), Ok(pos)) = (o.model(), o.position()) {
            viper::log!("  obj  {:5.1}m  {m} ({:016X}) at {:?}", here.distance(pos), m.hash(), pos);
        }
    }
    let log_name = viper::log_file_name();
    let _ = g.notify(&TR.f(
        "debug.inspected",
        &[
            ("peds", &format!("{}", peds.len())),
            ("vehicles", &format!("{}", cars.len())),
            ("objects", &format!("{}", objs.len())),
            ("file", &log_name),
        ],
    ));
    Ok(())
}

fn inspect_peds(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let my_handle = me.handle().ok();
    let here = me.position()?;
    let mut peds: Vec<_> = g
        .peds_near(here, INSPECT_RADIUS)
        .into_iter()
        .filter(|p| p.handle().ok() != my_handle)
        .collect();
    peds.sort_by(|a, b| {
        let da = a.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        let db = b.position().map(|p| here.distance(p)).unwrap_or(f32::MAX);
        da.total_cmp(&db)
    });
    viper::log!("inspect_peds: {} peds within {:.0}m", peds.len(), INSPECT_RADIUS);
    for p in &peds {
        if let (Ok(m), Ok(pos)) = (p.model(), p.position()) {
            viper::log!("  ped  {:5.1}m  {m} ({:016X}) at {:?}", here.distance(pos), m.hash(), pos);
        }
    }
    let log_name = viper::log_file_name();
    let _ = g.notify(&TR.f("debug.peds_logged", &[("count", &format!("{}", peds.len())), ("file", &log_name)]));
    Ok(())
}

fn look(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let cam = g.gameplay_camera();
    let dir = viper::camera::direction(cam.rotation);
    let from = cam.position;
    let to = from + dir * 120.0;
    let hit = g.raycast(from, to, viper::query::Hits::EVERYTHING, Some(&*me))?;
    let log_name = viper::log_file_name();
    match hit {
        Some(h) => {
            if let Some(ent) = h.entity {
                if let Ok(m) = ent.model() {
                    viper::log!("look: entity {m} ({:016X}) at {:?}", m.hash(), h.position);
                    g.notify(&TR.f("debug.look_entity", &[("hash", &format!("{:016X}", m.hash())), ("file", &log_name)]))?;
                    return Ok(());
                }
            }
            viper::log!("look: hit at {:?}", h.position);
            g.notify(&TR.f("debug.look_logged", &[("file", &log_name)]))?;
        }
        None => g.notify(&TR.t("debug.look_nothing"))?,
    }
    Ok(())
}

#[derive(Default)]
struct Trainer {
    /// Addresses of the characters listed on `WARP_PEDS` / `CONTROL_PEDS`.
    listed_peds: Vec<usize>,
    /// The player's own ped, saved before taking control of another character.
    saved_player_ped: Option<usize>,
    vehicles: Vec<VehicleModel>,
    listed: Vec<Model>,
    weapons: Vec<WeaponModel>,
    listed_weapons: Vec<WeaponModel>,
    weapon_cat: usize,
    vehicle_cat: usize,
    /// The weather types on the World page's Weather row (after "Natural").
    weather: Vec<(u32, &'static str)>,
    warp_spawned: bool,
    /// The prop models listed on World → Props.
    props: Vec<Model>,
    /// `[mod]` settings: the companion and prop models the Character rows and hotkeys spawn.
    companion: Option<Model>,
    prop: Option<Model>,
    /// Freeze time as the player set it (the game's clock pause flag also holds while a clock speed
    /// is set, so it can't tell).
    freeze_time: bool,
    skip_checkpoint: bool,
    skip_task: Option<TaskId>,
    relationship_mode: RelationshipMode,
    relationship_task: Option<TaskId>,
    fixed_criminal: Option<CriminalStatus>,
    criminal_task: Option<TaskId>,
    auto_money: bool,
    auto_money_task: Option<TaskId>,
    pocket_cap: Rc<PocketCap>,
    max_accuracy: bool,
    max_accuracy_task: Option<TaskId>,
    traffic_ram: bool,
    traffic_ram_task: Option<TaskId>,
    auto_repair_clean: bool,
    auto_repair_task: Option<TaskId>,
    vehicle_flight: bool,
    vehicle_flight_task: Option<TaskId>,
    /// More power: the cheat power held every tick and the top speed raised once on each vehicle
    /// the player drives.
    power: bool,
    power_task: Option<TaskId>,
    everyone_ignores: bool,
    everyone_ignores_task: Option<TaskId>,
    infinite_focus: bool,
    infinite_focus_task: Option<TaskId>,
    no_hunger: bool,
    no_hunger_task: Option<TaskId>,
    stats_natives: Rc<RefCell<StatsNatives>>,
    clock_minute_ms: Option<u32>,
    clock_hud: bool,
    clock_hud_24h: bool,
    clock_hud_task: Option<TaskId>,
    speed_hud: bool,
    speed_hud_task: Option<TaskId>,
    speed_hud_sub: Rc<RefCell<Option<viper::Subtitle>>>,
    veh_extras: veh_extras::VehExtras,
    story_flow: story_flow::StoryFlowState,
    world_extras: world_extras::WorldExtras,
    char_extras: char_extras::CharExtras,
    sandbox_props: sandbox_props::SandboxPropsState,
    extender: extender_menu::ExtenderMenuState,
}

/// Cancels the task in `slot` (if any) and keeps `next` there.
fn replace_task(g: &Game<'_>, slot: &mut Option<TaskId>, next: Option<TaskId>) {
    if let Some(id) = slot.take() {
        g.cancel(id);
    }
    *slot = next;
}

fn format_game_clock(hour: u32, minute: u32, use_24h: bool) -> String {
    let minute = format!("{minute:02}");
    if use_24h {
        TR.f("clock.time_24h", &[("hour", &format!("{hour:02}")), ("minute", &minute)])
    } else {
        let (h12, key) = match hour % 24 {
            0 => (12, "clock.time_am"),
            1..=11 => (hour % 24, "clock.time_am"),
            12 => (12, "clock.time_pm"),
            h => (h - 12, "clock.time_pm"),
        };
        TR.f(key, &[("hour", &format!("{h12}")), ("minute", &minute)])
    }
}

fn format_speed_engine_hud(speed_mps: f32, engine_on: bool) -> String {
    let s = if speed_mps.is_finite() && speed_mps > 0.0 { speed_mps } else { 0.0 };
    let mph = (s * 2.236_936_3 + 0.5) as u32;
    let kmh = (s * 3.6 + 0.5) as u32;
    format!("{mph} MPH  |  {kmh} KM/H  |  Engine: {}", if engine_on { "ON" } else { "OFF" })
}

fn clear_speed_hud_subtitle(g: &Game<'_>, slot: &RefCell<Option<viper::Subtitle>>) {
    if let Some(prev) = slot.borrow_mut().take() {
        g.remove_subtitle(prev);
    }
}

fn start_speed_hud_task(g: &Game<'_>, slot: Rc<RefCell<Option<viper::Subtitle>>>) -> TaskId {
    let last_text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
    let ticks_since_draw = Rc::new(Cell::new(0u32));
    g.every(200, move |g| {
        let player = g.player().ok();
        let vehicle = player.as_ref().and_then(|p| p.vehicle().ok().flatten());
        let Some(v) = vehicle else {
            clear_speed_hud_subtitle(g, &slot);
            last_text.borrow_mut().clear();
            ticks_since_draw.set(0);
            return Ok(viper::Flow::Continue);
        };
        let speed = v.speed().unwrap_or(0.0);
        let engine_on = v.is_engine_on().unwrap_or(false);
        let text = format_speed_engine_hud(speed, engine_on);
        let ticks = ticks_since_draw.get().saturating_add(1);
        if *last_text.borrow() != text || ticks >= 8 {
            clear_speed_hud_subtitle(g, &slot);
            if let Ok(sub) = g.subtitle(&text, 2500) {
                *slot.borrow_mut() = Some(sub);
            }
            *last_text.borrow_mut() = text;
            ticks_since_draw.set(0);
        } else {
            ticks_since_draw.set(ticks);
        }
        Ok(viper::Flow::Continue)
    })
}

fn start_clock_hud_task(g: &Game<'_>, use_24h: bool) -> TaskId {
    let (h, m) = g.clock();
    let _ = g.clear_help_text();
    let _ = g.help_text(&format_game_clock(h, m, use_24h), 15_000);
    let last = Rc::new(Cell::new((h, m)));
    let ticks_since_draw = Rc::new(Cell::new(0u32));
    g.every(1000, move |g| {
        let now = g.clock();
        let ticks = ticks_since_draw.get().saturating_add(1);
        // Clear the previous hint before pushing the new one: GTA VI's hint box queues new
        // messages behind an active hint, so calling help_text_until_cleared without clearing
        // caused the clock to freeze on its initial time and ignore 24h toggles.
        // Also refresh every 12s so slow time scales (e.g. 1:1 real time) never fade out.
        if now != last.get() || ticks >= 12 {
            last.set(now);
            ticks_since_draw.set(0);
            let _ = g.clear_help_text();
            let _ = g.help_text(&format_game_clock(now.0, now.1, use_24h), 15_000);
        } else {
            ticks_since_draw.set(ticks);
        }
        Ok(viper::Flow::Continue)
    })
}

/// A clock speed choice as the World page shows it ("Default", "1:1 Real Time", "2s/min").
fn clock_speed_label(ms: Option<u32>) -> String {
    match ms {
        None => TR.t("world.clock_speed_default"),
        Some(60_000) => TR.t("world.clock_speed_real"),
        Some(ms) if ms % 1000 == 0 => TR.f("world.clock_speed_secs", &[("seconds", &format!("{}", ms / 1000))]),
        Some(ms) => TR.f("world.clock_speed_secs", &[("seconds", &format!("{}.{}", ms / 1000, (ms % 1000) / 100))]),
    }
}

/// The relationship choices on the Player page, in order: natural, keep from dropping, then held
/// at each tier.
fn relationship_options() -> Vec<String> {
    let mut v = alloc::vec![TR.t("relationship.natural"), TR.t("relationship.prevent")];
    v.extend(RelationshipLevel::ALL.iter().map(|&l| relationship_label(l)));
    v
}

/// The criminal profile choices: natural, then held at each tier.
fn criminal_options() -> Vec<String> {
    let mut v = alloc::vec![TR.t("criminal.natural")];
    v.extend(CriminalStatus::ALL.iter().map(|&c| criminal_label(c)));
    v
}

/// The prop models of the objects near `at`, nearest first, each once, that can be placed again:
/// props don't stream through model requests, so only a model whose data is in memory (an object
/// of it in the world with its drawable) can be spawned.
fn nearby_prop_models(g: &Game<'_>, at: Vec3, limit: usize) -> Vec<(Model, f32)> {
    let mut out: Vec<(Model, f32)> = Vec::new();
    for o in g.objects_near(at, PROP_SEARCH_RADIUS) {
        let Ok(model) = o.model() else { continue };
        if model.hash() == 0 || out.iter().any(|(m, _)| *m == model) {
            continue;
        }
        if viper::__private::rt::engine::object_model_in_use(model.hash()).is_none() {
            continue;
        }
        let dist = o.position().map_or(0.0, |p| p.distance(at));
        out.push((model, dist));
        if out.len() >= limit {
            break;
        }
    }
    out
}

/// Places a prop 2 m in front of the player: `model`, or the nearest prop model that can be placed.
///
/// Evidence: the old path waited for a model request that never reports a prop loaded ("condition
/// did not hold within 6000 ms" on 2026-12-12); props are placed straight from the loaded model now.
fn spawn_prop(g: &Game<'_>, model: Option<Model>) -> Result<()> {
    let me = g.player()?;
    let at = me.ahead(PROP_DISTANCE_M)?;
    let heading = me.heading()?;
    let candidates: Vec<Model> = match model {
        Some(m) => alloc::vec![m],
        None => nearby_prop_models(g, at, 8).into_iter().map(|(m, _)| m).collect(),
    };
    for m in candidates {
        match g.spawn_object_on_ground(m, at, heading) {
            Ok(_) => {
                let _ = g.notify(&TR.t("character.prop_placed"));
                return Ok(());
            }
            Err(Error::ModelNotLoaded) => continue,
            Err(e) => return Err(e),
        }
    }
    let _ = g.notify(&TR.t("character.prop_not_loaded"));
    Ok(())
}

/// Spawns a companion 3 m in front of the player: `model`, or the nearest ped's (else the player's).
pub(crate) fn spawn_companion(g: &Game<'_>, model: Option<Model>) -> Result<()> {
    let me = g.player()?;
    let at = me.ahead(COMPANION_DISTANCE_M)?;
    let model = match model {
        Some(m) => m,
        None => g
            .peds_near(at, COPY_RADIUS_M)
            .first()
            .and_then(|p| p.model().ok())
            .or_else(|| me.model().ok())
            .ok_or(Error::NotFound)?,
    };
    g.sequence("viper/companion")
        .require(MODEL_WAIT_MS, move |g| g.request_model(model).unwrap_or(false))
        .then(move |g| {
            let me = g.player()?;
            let heading = me.heading()? + core::f32::consts::PI;
            let ped = g.spawn_ped(model, me.ahead(COMPANION_DISTANCE_M)?, heading)?;
            let _ = ped.reset_alpha();
            let _ = g.notify(&TR.t("character.companion_spawned"));
            Ok(())
        })
        .start();
    Ok(())
}

impl Trainer {
    /// Other characters near the player: story characters (Jason, Lucia, Mandy) anywhere loaded,
    /// then the nearest others within `CHAR_SEARCH_RADIUS`.
    fn nearby_characters_page(&mut self, g: &Game<'_>, page_id: u32, title: &str) -> Result<Page> {
        let me = g.player()?;
        let here = me.position()?;
        let my_addr = me.entity().address();
        let mut found: Vec<(bool, f32, usize, String)> = Vec::new();
        for p in g.peds() {
            let addr = p.entity().address();
            if addr == my_addr {
                continue;
            }
            if page_id == CONTROL_PEDS && !is_controllable(&p) {
                continue;
            }
            let Ok(pos) = p.position() else { continue };
            let dist = pos.distance(here);
            let story = story_name(p.model().unwrap_or(Model::from_hash(0)));
            if story.is_none() && dist > CHAR_SEARCH_RADIUS {
                continue;
            }
            found.push((story.is_some(), dist, addr, character_name(&p)));
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal)));
        found.truncate(CHAR_LIST_LIMIT);
        self.listed_peds = found.iter().map(|c| c.2).collect();
        let rows = if found.is_empty() {
            alloc::vec![Row::action(TR.t("character.none_nearby")).id("none")]
        } else {
            found
                .into_iter()
                .map(|(_, dist, _, name)| Row::action(name).detail(TR.f("character.distance", &[("meters", &format!("{dist:.0}"))])))
                .collect()
        };
        let key = if page_id == WARP_PEDS { "warp" } else { "control" };
        Ok(Page::new(page_id, title, rows).key(key))
    }

    fn main_page(g: &Game<'_>) -> Page {
        let auto_load = auto_load_enabled(g);
        let exp_unlocked = experimental_unlocked(g);
        let saved_count = count_remembered_settings(g);
        let save_detail = if saved_count == 0 {
            String::from("auto-saved")
        } else {
            format!("{saved_count} saved")
        };
        Page::new(
            MAIN,
            TR.t("main.title"),
            alloc::vec![
                Row::submenu(TR.t("player.title")).id("player").description(TR.t("main.player_desc")),
                Row::submenu(TR.t("vehicles.title")).id("vehicles").description(TR.t("main.vehicles_desc")),
                Row::submenu(TR.t("weapons.title")).id("weapons").description(TR.t("main.weapons_desc")),
                Row::submenu(TR.t("character.title")).id("character").description(TR.t("main.character_desc")),
                Row::submenu(TR.t("teleport.title")).id("teleport").description(TR.t("main.teleport_desc")),
                Row::submenu(TR.t("world.title")).id("world").description(TR.t("main.world_desc")),
                Row::submenu("Story Flow & Save Guard")
                    .id("story_flow")
                    .description("266 Story Flow nodes, 105 Script Stages, Active Node Pass/Skip & Save Protection."),
                Row::submenu("Sandbox Toys & Prop Sets")
                    .id("sandbox_props")
                    .description("17 Sandbox Toys, 4,774 Human-Scale Props & Persistent Saved Prop Sets."),
                Row::submenu("Extender, Scripts & Profiler")
                    .id("extender")
                    .description("In-Game Luau Script Manager, VFS Manager & Live Performance Profiler."),
                Row::submenu(TR.t("debug.title")).id("debug").description(TR.t("main.debug_desc")),
                Row::toggle("Auto-Load on Startup", auto_load)
                    .id("auto_load")
                    .no_remember()
                    .description("Automatically restore saved trainer toggles & EXP settings on startup."),
                Row::toggle("Unlock Experimental (EXP)", exp_unlocked)
                    .id("unlock_exp")
                    .no_remember()
                    .description("Unlock Experimental (EXP) toggles & allow them to auto-load on startup."),
                Row::action("Save Settings Now")
                    .id("save_settings")
                    .detail(save_detail)
                    .description("Toggles auto-save to store.txt; press to force-save all settings immediately."),
                Row::action("Version")
                    .id("version")
                    .detail(format!("v{MOD_VERSION}"))
                    .description("Currently loaded VIper Pro Trainer build version."),
            ],
        )
        .key("main")
    }

    /// Switches off every cheat that keeps running (a multiplayer server without cheats): the
    /// player's toggles and proofs, and the helper tasks. Best effort; what the game refuses stays.
    fn stand_down(&mut self, g: &Game<'_>) {
        if let Ok(me) = g.player() {
            let _ = me.set_invincible(false);
            let _ = me.set_infinite_ammo(false);
            let _ = me.set_infinite_stamina(false);
            let _ = me.set_run_speed(1.0);
            let _ = me.set_vehicle_invincible(false);
            for d in [DamageType::BULLET, DamageType::FIRE, DamageType::EXPLOSION, DamageType::FALL] {
                let _ = me.set_proof(d, false);
            }
            if never_wanted_state() {
                let _ = me.never_wanted(false);
                set_never_wanted_state(false);
            }
            if self.everyone_ignores {
                let _ = me.set_ignored_by_everyone(false);
                let _ = me.set_ignored_by_police(false);
            }
        }
        for task in [
            &mut self.auto_money_task,
            &mut self.max_accuracy_task,
            &mut self.traffic_ram_task,
            &mut self.auto_repair_task,
            &mut self.vehicle_flight_task,
            &mut self.power_task,
            &mut self.everyone_ignores_task,
            &mut self.infinite_focus_task,
            &mut self.no_hunger_task,
        ] {
            if let Some(id) = task.take() {
                g.cancel(id);
            }
        }
        self.auto_money = false;
        self.max_accuracy = false;
        self.traffic_ram = false;
        self.auto_repair_clean = false;
        self.vehicle_flight = false;
        self.power = false;
        self.everyone_ignores = false;
        self.infinite_focus = false;
        self.no_hunger = false;
        self.veh_extras.stand_down(g);
        self.world_extras.stand_down(g);
        self.sandbox_props.stand_down(g);
        viper::log!("trainer: cheats denied by the multiplayer server; toggles switched off");
    }

    fn relationship_index(&self) -> usize {
        match &self.relationship_mode {
            RelationshipMode::Natural => 0,
            RelationshipMode::PreventDecrease => 1,
            RelationshipMode::Locked(l) => 1 + l.level() as usize,
        }
    }

    fn player_page(&self, g: &Game<'_>) -> Result<Page> {
        let me = g.player()?;
        let cash: String = me.cash().map_or(String::from("-"), dollars);
        let crim = self.fixed_criminal.map_or(0, |c| c.level() as usize);
        Ok(Page::new(
            PLAYER,
            TR.t("player.title"),
            alloc::vec![
                Row::action(TR.t("player.heal")).id("heal").description(TR.t("player.heal_desc")),
                Row::toggle(TR.t("player.invincible"), me.is_invincible()?).id("invincible").description(TR.t("player.invincible_desc")),
                Row::toggle(TR.t("player.never_wanted"), never_wanted_state()).id("never_wanted").description(TR.t("player.never_wanted_desc")),
                Row::int(TR.t("player.wanted_level"), i64::from(me.wanted_level().unwrap_or(0)), 0, 5, 1)
                    .id("wanted_level")
                    .no_remember()
                    .description(TR.t("player.wanted_level_desc")),
                Row::action(TR.t("player.clear_wanted")).id("clear_wanted").description(TR.t("player.clear_wanted_desc")),
                Row::toggle(TR.t("player.infinite_ammo"), me.has_infinite_ammo())
                    .id("infinite_ammo")
                    .status(Status::Experimental)
                    .description(TR.t("player.infinite_ammo_desc")),
                Row::toggle(TR.t("player.infinite_stamina"), me.has_infinite_stamina()?)
                    .id("infinite_stamina")
                    .status(Status::Experimental)
                    .description(TR.t("player.infinite_stamina_desc")),
                Row::toggle(TR.t("player.fast_run"), me.run_speed() > 1.0)
                    .id("fast_run")
                    .status(Status::Experimental)
                    .description(TR.t("player.fast_run_desc")),
                Row::toggle(TR.t("player.bulletproof"), me.is_proof(DamageType::BULLET)?).id("bulletproof").status(Status::Experimental),
                Row::toggle(TR.t("player.fireproof"), me.is_proof(DamageType::FIRE)?).id("fireproof"),
                Row::toggle(TR.t("player.explosion_proof"), me.is_proof(DamageType::EXPLOSION)?).id("explosion_proof"),
                Row::toggle(TR.t("player.no_fall_damage"), me.is_proof(DamageType::FALL)?).id("no_fall_damage"),
                Row::toggle(TR.t("player.no_ragdoll"), false)
                    .id("no_ragdoll")
                    .status(Status::Unavailable)
                    .description(TR.t("player.no_ragdoll_unavailable")),
                Row::list(TR.t("player.relationship"), relationship_options(), self.relationship_index())
                    .id("relationship")
                    .wrap(false)
                    .description(TR.t("player.relationship_desc")),
                Row::list(TR.t("player.criminal"), criminal_options(), crim)
                    .id("criminal")
                    .wrap(false)
                    .description(TR.t("player.criminal_desc")),
                Row::submenu(TR.t("money.title")).id("money").detail(cash).description(TR.t("player.money_desc")),
                Row::toggle(TR.t("player.everyone_ignores"), self.everyone_ignores)
                    .id("everyone_ignores")
                    .status(Status::Experimental)
                    .description(TR.t("player.everyone_ignores_desc")),
                Row::action(TR.t("player.restore_body"))
                    .id("restore_body")
                    .status(Status::Experimental)
                    .description(TR.t("player.restore_body_desc")),
                Row::action(TR.t("player.max_stats")).id("max_stats").description(TR.t("player.max_stats_desc")),
                Row::toggle(TR.t("player.infinite_focus"), self.infinite_focus)
                    .id("infinite_focus")
                    .status(Status::Experimental)
                    .description(TR.t("player.infinite_focus_desc")),
                Row::toggle(TR.t("player.no_hunger"), self.no_hunger).id("no_hunger").description(TR.t("player.no_hunger_desc")),
                Row::submenu("Training & Fitness (8 Skills)")
                    .id("training_fitness")
                    .description("Set Stamina, Strength, Lung Capacity, Driving, Flying, Shooting, Stealth & Mental State (0-100)."),
            ],
        )
        .key("player"))
    }

    fn money_page(&self, g: &Game<'_>) -> Page {
        let have = g.player().ok().and_then(|p| p.cash().ok());
        let mut rows: Vec<Row> = MONEY_GIFTS
            .iter()
            .map(|&(id, a)| Row::action(TR.f("money.give", &[("amount", &dollars(a))])).id(id))
            .collect();
        let cap = current_wallet_cap();
        rows.push(Row::action(TR.t("money.fill")).id("fill").detail(pocket_cap_label(cap)).description(TR.t("money.fill_desc")));
        rows.push(Row::toggle(TR.t("money.auto_fill"), self.auto_money).id("auto_fill").description(TR.t("money.auto_fill_desc")));
        let chosen = self.pocket_cap.chosen();
        let options: Vec<String> = POCKET_CAPS.iter().map(|&c| pocket_cap_label(c)).collect();
        let index = POCKET_CAPS.iter().position(|&c| c == chosen).unwrap_or(0);
        let description = if cap != chosen && POCKET_CAPS.contains(&cap) {
            TR.f("money.cap_other_mod", &[("cap", &pocket_cap_label(chosen)), ("other", &pocket_cap_label(cap))])
        } else {
            TR.t("money.pocket_cap_desc")
        };
        rows.push(Row::list(TR.t("money.pocket_cap"), options, index).id("pocket_cap").wrap(false).description(description));
        rows.push(Row::submenu(TR.t("money.set_wallet")).id("set_wallet").description(TR.t("money.set_wallet_desc")));
        rows.push(
            Row::submenu("Wallet / Bank / Stash & Transfers")
                .id("bank_stash")
                .description("Inspect and edit Wallet, Bank, and Safehouse Stash balances and transfer cash between slots."),
        );
        let title = match have {
            Some(c) => TR.f("money.title_cash", &[("cash", &dollars(c))]),
            None => TR.t("money.title"),
        };
        Page::new(MONEY, title, rows).key("money")
    }

    fn wallet_set_page(&self, g: &Game<'_>) -> Page {
        let cap = current_wallet_cap();
        let rows = WALLET_SET_PRESETS
            .iter()
            .map(|&(id, p)| {
                let amount = wallet_preset_amount(p);
                let row = Row::action(wallet_preset_label(p)).id(id);
                if p.is_none() {
                    row.detail(dollars_i64(amount)).description(TR.t("money.half_of_cap_desc"))
                } else if amount > cap {
                    row.detail(TR.f("money.preset_cap", &[("cap", &dollars_i64(cap))]))
                        .description(TR.t("money.preset_above_cap_desc"))
                } else {
                    row.description(TR.t("money.preset_desc"))
                }
            })
            .collect();
        let title = match g.player().ok().and_then(|p| p.cash().ok()) {
            Some(c) => TR.f("money.set_wallet_title_cash", &[("cash", &dollars(c))]),
            None => TR.t("money.set_wallet"),
        };
        Page::new(WALLET_SET, title, rows).key("wallet")
    }

    fn vehicles_page(&self, g: &Game<'_>) -> Page {
        let in_car = g.player().ok().is_some_and(|p| p.vehicle().ok().flatten().is_some());
        let invincible = g.player().is_ok_and(|p| p.vehicle_invincible());
        let engine = with_vehicle(g, |v| v.is_engine_on()).unwrap_or(false);
        Page::new(
            VEHICLES,
            TR.t("vehicles.title"),
            alloc::vec![
                Row::action(TR.t("vehicles.repair")).id("repair").description(TR.t("vehicles.repair_desc")),
                Row::action(TR.t("vehicles.flip")).id("flip").description(TR.t("vehicles.flip_desc")),
                Row::action(TR.t("vehicles.boost")).id("boost").description(TR.t("vehicles.boost_desc")),
                Row::toggle(TR.t("vehicles.invincible"), invincible).id("invincible").description(TR.t("vehicles.invincible_desc")),
                Row::toggle(TR.t("vehicles.engine"), engine).id("engine").no_remember().description(TR.t("vehicles.engine_desc")),
                Row::toggle(TR.t("vehicles.power"), self.power).id("power").description(TR.t("vehicles.power_desc")),
                Row::toggle(TR.t("vehicles.traffic_ram"), self.traffic_ram).id("traffic_ram").description(TR.t("vehicles.traffic_ram_desc")),
                Row::toggle(TR.t("vehicles.auto_repair"), self.auto_repair_clean).id("auto_repair").description(TR.t("vehicles.auto_repair_desc")),
                Row::toggle(TR.t("vehicles.flight"), self.vehicle_flight).id("flight").description(TR.t("vehicles.flight_desc")),
                Row::action(TR.t("vehicles.delete")).id("delete").description(TR.t("vehicles.delete_desc")),
                Row::toggle(TR.t("vehicles.warp"), self.warp_spawned).id("warp").description(TR.t("vehicles.warp_desc")),
                Row::toggle("Speed & Engine HUD", self.speed_hud)
                    .id("speed_hud")
                    .description("Shows live vehicle speed (MPH / KM/H) and engine state (ON / OFF) in the bottom-center HUD while driving."),
                Row::submenu("Auto Drive")
                    .id("auto_drive")
                    .detail(if autodrive::active() { "ON" } else { "" })
                    .description("Drive to the map waypoint or active mission marker on autopilot (Home; double-tap Home for mission marker)."),
                Row::toggle("Auto-Drive: Mission Markers", autodrive::mission_markers_enabled())
                    .id("auto_drive_mission_markers")
                    .no_remember()
                    .description("Fall back to the active mission/objective marker when no manual waypoint is set (also in Auto Drive settings)."),
                Row::submenu(TR.t("vehicles.spawn_by_type"))
                    .id("spawn_by_type")
                    .description(TR.t(if in_car { "vehicles.spawn_exit_first" } else { "vehicles.spawn_by_type_desc" })),
                Row::submenu("Full Catalog & Police/Military Presets (409)")
                    .id("veh_full_catalog")
                    .detail(format!("+{} PSM", veh_extras::VehExtras::psm_preset_count()))
                    .description("329 base models + 80 factory presets (including 73 Police, Service & Military presets) with search."),
                Row::action("Spawn Vehicle by Name / 0xHash")
                    .id("veh_spawn_custom")
                    .detail("INPUT")
                    .description("Type any vehicle model name (MM3-64) or 64-bit 0xHash to spawn."),
                Row::submenu("Handling / Drift / Stance")
                    .id("veh_handling")
                    .marked(self.veh_extras.handling.borrow().is_active())
                    .description("Drift Mode, Traction/Downforce, Power, Suspension Stance Height, Gravity, Brakes, Inf Nitrous & Fuel."),
                Row::submenu(TR.t("vehicles.garage")).id("garage").description(TR.t("vehicles.garage_desc")),
            ],
        )
        .key("vehicles")
    }

    fn weapons_page(&self, g: &Game<'_>) -> Result<Page> {
        let mut rows = alloc::vec![
            Row::action(TR.t("weapons.refill")).id("refill"),
            // The same switch as Player → Infinite Ammo, which is the one remembered.
            Row::toggle(TR.t("weapons.infinite_ammo"), g.player()?.has_infinite_ammo())
                .id("infinite_ammo")
                .no_remember()
                .status(Status::Experimental),
            Row::toggle(TR.t("weapons.max_accuracy"), self.max_accuracy)
                .id("max_accuracy")
                .status(Status::Experimental)
                .description(TR.t("weapons.max_accuracy_desc")),
            Row::action(TR.t("weapons.drop")).id("drop"),
            Row::submenu("Repair Weapon Wheel")
                .id("repair_wheel")
                .description("Throwables (grenades, sticky bombs...) the wheel can't select or that drop again on pickup: removes the broken ones and gives the rest back."),
        ];
        rows.extend(WEAP_GROUPS.iter().enumerate().map(|(i, &(id, key))| {
            let row = Row::submenu(TR.t(key)).id(id);
            if i == 0 { row.description(TR.t("weapons.all_desc")) } else { row }
        }));
        Ok(Page::new(WEAPONS, TR.t("weapons.title"), rows).key("weapons"))
    }

    fn character_page(&self) -> Page {
        Page::new(
            CHARACTER,
            TR.t("character.title"),
            alloc::vec![
                Row::action(TR.t("character.reset")).id("reset"),
                Row::action(CHARACTERS[0].0).id("jason"),
                Row::action(TR.t("character.spawn_companion")).id("spawn_companion"),
                Row::action(TR.t("character.spawn_prop")).id("spawn_prop").description(TR.t("character.spawn_prop_desc")),
                Row::action(TR.t("character.nearest_visible")).id("nearest_visible").description(TR.t("character.nearest_visible_desc")),
                Row::submenu(TR.t("character.warp")).id("warp").description(TR.t("character.warp_desc")),
                Row::submenu(TR.t("character.control")).id("control").description(TR.t("character.control_desc")),
                Row::submenu("Ped Catalog (2,530) & Companions")
                    .id("ped_catalog")
                    .description("Searchable crash-free model changer & companion spawner (Save Protection integrated)."),
                Row::submenu("Wardrobe (6,311), Randomizer & Locks")
                    .id("wardrobe")
                    .description("6,311 clothing/hair/body items, SplitMix64 Randomizer & per-slot Wardrobe Locks."),
                Row::submenu("Scenarios (742)")
                    .id("scenarios")
                    .description("Search and start any of 742 verified 1.0.2.1 NPC scenarios."),
                Row::submenu("Animation Player (48+ & Custom)")
                    .id("anim_player")
                    .description("48 categorized presets + custom dict:clip streaming player with Loop/Upper/Freeze controls."),
                Row::submenu("Save Protection")
                    .id("save_protection")
                    .marked(self.story_flow.is_disguised())
                    .description("Monitors active saves, warns while disguised as an NPC, and restores Safe Protagonist."),
            ],
        )
        .key("character")
    }

    fn teleport_page(&self, g: &Game<'_>) -> Page {
        let mut rows = alloc::vec![
            Row::action(TR.t("teleport.waypoint"))
                .id("waypoint")
                .status(Status::Experimental)
                .description(TR.t("teleport.waypoint_desc")),
            Row::submenu(TR.t("teleport.presets")).id("presets"),
            Row::submenu("Leonida World POIs (2,757)")
                .id("world_pois")
                .detail("16 cats")
                .description("Searchable teleport browser for 2,757 verified Leonida shops, safehouses, gyms & landmarks."),
        ];
        rows.extend(slot_rows(g));
        Page::new(TELEPORT, TR.t("teleport.title"), rows).key("teleport")
    }

    fn world_page(&mut self, g: &Game<'_>) -> Page {
        self.weather = g.weather_types().into_iter().filter(|&(_, n)| !n.is_empty()).collect();
        let held = g.held_weather();
        let mut weather = alloc::vec![TR.t("world.weather_natural")];
        weather.extend(self.weather.iter().map(|&(_, n)| String::from(n)));
        let weather_index = held.and_then(|h| self.weather.iter().position(|&(w, _)| w == h)).map_or(0, |i| i + 1);
        let hour = g.clock().0;
        let times: Vec<String> = TIMES.iter().map(|&(key, h)| format!("{} {h}:00", TR.t(key))).collect();
        // The preset nearest the clock now (hours wrap round midnight).
        let time_index = TIMES
            .iter()
            .enumerate()
            .min_by_key(|(_, &(_, h))| {
                let d = (hour + 24 - h) % 24;
                d.min(24 - d)
            })
            .map_or(0, |(i, _)| i);
        let clock_index = CLOCK_PRESETS.iter().position(|&p| p == self.clock_minute_ms).unwrap_or(0);
        let speed = f64::from(g.slow_motion().unwrap_or(1.0));
        let rows = alloc::vec![
            Row::action(TR.t("world.waypoint"))
                .id("waypoint")
                .status(Status::Experimental)
                .description(TR.t("world.waypoint_desc")),
            Row::list(TR.t("world.time_of_day"), times, time_index).id("time_of_day").no_remember().description(TR.t("world.time_of_day_desc")),
            Row::toggle(TR.t("world.freeze_time"), self.freeze_time).id("freeze_time"),
            Row::list(TR.t("world.weather"), weather, weather_index).id("weather").status(Status::Experimental),
            Row::float(TR.t("world.game_speed"), speed, GAME_SPEED_MIN, 1.0, GAME_SPEED_STEP)
                .id("game_speed")
                .detail("x")
                .description(TR.t("world.game_speed_desc")),
            Row::action(TR.t("world.clear_area")).id("clear_area").description(TR.t("world.clear_area_desc")),
            Row::action(TR.t("world.skip_mission")).id("skip_mission").status(Status::Experimental),
            Row::toggle(TR.t("world.skip_checkpoint"), self.skip_checkpoint).id("skip_checkpoint").status(Status::Experimental),
            Row::action(TR.t("world.skip_cutscene")).id("skip_cutscene").status(Status::Experimental),
            Row::submenu(TR.t("world.props")).id("props").description(TR.t("world.props_desc")),
            Row::list(TR.t("world.clock_speed"), CLOCK_PRESETS.iter().map(|&p| clock_speed_label(p)).collect(), clock_index)
                .id("clock_speed")
                .wrap(false)
                .description(TR.t("world.clock_speed_desc")),
            Row::toggle(TR.t("world.clock_hud"), self.clock_hud).id("clock_hud").status(Status::Experimental).description(TR.t("world.clock_hud_desc")),
            Row::toggle(TR.t("world.clock_24h"), self.clock_hud_24h).id("clock_24h").status(Status::Experimental).description(TR.t("world.clock_24h_desc")),
            Row::submenu("Ocean Waves & Flood Leonida")
                .id("ocean_water")
                .description("Ocean Beaufort scale (-1..12) and Flood Leonida water height (-10..+100m)."),
            Row::submenu("6-DoF Photo Mode / Free-Cam")
                .id("photo_mode")
                .description("Free-Cam flight, speed, FOV 20..120, roll -90..+90, Freeze World & Hide HUD."),
            Row::submenu("Story Flow & Save Protection (266)")
                .id("story_flow")
                .description("266 Story Flow nodes, 105 Script Stages, Active Node Pass/Skip & Save Protection."),
            Row::submenu("Sandbox Toys (17)")
                .id("sandbox_toys")
                .description("Super Jump, Explosive Melee/Ammo, Fire Ammo, Forcefield, Magnet, Gravity Gun, EMP, Black Hole & more."),
            Row::submenu("Object Spawner (4,774) & Prop Sets")
                .id("prop_spawner")
                .description("Human-scale object spawner (4,774 props + custom hash) and persistent Saved Prop Sets."),
        ];
        Page::new(WORLD, TR.t("world.title"), rows).key("world")
    }

    fn debug_page() -> Page {
        let file = viper::log_file_name();
        let file = [("file", &*file)];
        Page::new(
            INSPECTOR,
            TR.t("debug.title"),
            alloc::vec![
                Row::action(TR.t("debug.inspector")).id("inspector").description(TR.f("debug.inspector_desc", &file)),
                Row::action(TR.t("debug.peds")).id("peds").description(TR.f("debug.peds_desc", &file)),
                Row::action(TR.t("debug.look")).id("look").description(TR.f("debug.look_desc", &file)),
                Row::action(TR.t("debug.coords")).id("coords"),
            ],
        )
        .key("debug")
    }

    fn props_page(&mut self, g: &Game<'_>) -> Result<Page> {
        let here = g.player()?.position()?;
        let found = nearby_prop_models(g, here, PROP_LIST_LIMIT);
        self.props = found.iter().map(|&(m, _)| m).collect();
        let rows = if found.is_empty() {
            alloc::vec![Row::action(TR.t("world.props_none")).id("none")]
        } else {
            found
                .iter()
                .map(|&(m, d)| Row::action(format!("{:#018x}", m.hash())).detail(TR.f("character.distance", &[("meters", &format!("{d:.0}"))])))
                .collect()
        };
        Ok(Page::new(PROPS, TR.t("world.props_title"), rows).key("props"))
    }

    /// Relationship choice `index` ([`relationship_options`]): natural, keep from dropping, or
    /// held at a tier.
    fn set_relationship(&mut self, g: &Game<'_>, index: usize) -> Result<()> {
        let level = match index {
            0 | 1 => None,
            i => Some(*RelationshipLevel::ALL.get(i - 2).ok_or(Error::InvalidArgument("no such tier"))?),
        };
        let task = match (index, level) {
            (0, _) => {
                self.relationship_mode = RelationshipMode::Natural;
                let _ = g.notify(&TR.t("relationship.now_natural"));
                None
            }
            (1, _) => {
                let start = g.relationship_level()?;
                let floor_task = Cell::new(start);
                self.relationship_mode = RelationshipMode::PreventDecrease;
                let _ = g.notify(&TR.f("relationship.now_no_drop", &[("level", &relationship_label(start))]));
                Some(g.every(2000, move |g| {
                    if let Ok(now) = g.relationship_level() {
                        if now.level() > floor_task.get().level() {
                            floor_task.set(now);
                        } else if now.level() < floor_task.get().level() {
                            let _ = g.set_relationship_level(floor_task.get());
                        }
                    }
                    Ok(viper::Flow::Continue)
                }))
            }
            (_, Some(level)) => {
                g.set_relationship_level(level)?;
                self.relationship_mode = RelationshipMode::Locked(level);
                let _ = g.notify(&TR.f("relationship.now_locked", &[("level", &relationship_label(level))]));
                Some(g.every(2000, move |g| {
                    let _ = g.set_relationship_level(level);
                    Ok(viper::Flow::Continue)
                }))
            }
            _ => None,
        };
        replace_task(g, &mut self.relationship_task, task);
        Ok(())
    }

    /// Criminal profile choice `index` ([`criminal_options`]): natural, or held at a tier.
    fn set_criminal(&mut self, g: &Game<'_>, index: usize) -> Result<()> {
        let task = match index.checked_sub(1) {
            None => {
                self.fixed_criminal = None;
                let _ = g.notify(&TR.t("criminal.now_natural"));
                None
            }
            Some(i) => {
                let status = *CriminalStatus::ALL.get(i).ok_or(Error::InvalidArgument("no such tier"))?;
                g.set_criminal_status(status)?;
                self.fixed_criminal = Some(status);
                let _ = g.notify(&TR.f("criminal.now_locked", &[("level", &criminal_label(status))]));
                Some(g.every(2000, move |g| {
                    let _ = g.set_criminal_status(status);
                    Ok(viper::Flow::Continue)
                }))
            }
        };
        replace_task(g, &mut self.criminal_task, task);
        Ok(())
    }

    /// A row with an id was selected (actions and submenus).
    fn selected(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str) -> Result<()> {
        match (page, id) {
            (MAIN, "player") => menu.push(self.player_page(g)?),
            (MAIN, "vehicles") => menu.push(self.vehicles_page(g)),
            (MAIN, "weapons") => menu.push(self.weapons_page(g)?),
            (MAIN, "character") => menu.push(self.character_page()),
            (MAIN, "teleport") => menu.push(self.teleport_page(g)),
            (MAIN, "world") => menu.push(self.world_page(g)),
            (MAIN, "story_flow") => menu.push(self.story_flow.main_page(g)),
            (MAIN, "sandbox_props") => menu.push(
                Page::new(
                    SANDBOX_HUB,
                    "Sandbox Toys & Prop Sets",
                    alloc::vec![
                        Row::submenu("Sandbox Toys (17)")
                            .id("sandbox_toys")
                            .description("Super Jump, Explosive Melee/Ammo, Fire Ammo, Forcefield, Magnet, Gravity Gun, EMP, Black Hole & more."),
                        Row::submenu("Object Spawner (4,774) & Saved Prop Sets")
                            .id("prop_spawner")
                            .description("Searchable human-scale prop library, custom hash spawner & persistent Saved Prop Sets."),
                    ],
                )
                .key("sandbox_hub"),
            ),
            (MAIN, "extender") => {
                let pg = self.extender.main_page(g);
                menu.push(pg);
            }
            (MAIN, "debug") => menu.push(Self::debug_page()),
            (MAIN, "save_settings") => {
                if menu.experimental() && g.store().get("menu.experimental").as_deref() != Some("1") {
                    let _ = g.store().set("menu.experimental", "1");
                }
                let saved = count_remembered_settings(g);
                let auto_on = auto_load_enabled(g);
                let exp_on = menu.experimental() || experimental_unlocked(g);
                let _ = g.store().save();
                if let Some(r) = menu.row_mut("save_settings") {
                    r.detail = if saved == 0 {
                        String::from("auto-saved")
                    } else {
                        format!("{saved} saved")
                    };
                }
                let _ = g.notify(&format!(
                    "Trainer v{MOD_VERSION}: saved {saved} setting(s) (Auto-Load: {}, EXP: {})",
                    if auto_on { "ON" } else { "OFF" },
                    if exp_on { "Unlocked" } else { "Locked" },
                ));
            }
            (MAIN, "version") => {
                let _ = g.notify(&format!("VIper Pro Trainer v{MOD_VERSION}"));
            }
            (SANDBOX_HUB, "sandbox_toys") => menu.push(self.sandbox_props.toys_page()),
            (SANDBOX_HUB, "prop_spawner") => menu.push(self.sandbox_props.prop_spawner_page()),

            (PLAYER, "heal") => {
                g.player()?.heal()?;
                let _ = g.notify(&TR.t("player.healed"));
            }
            (PLAYER, "clear_wanted") => {
                g.player()?.clear_wanted_level()?;
                let _ = g.notify(&TR.t("player.wanted_cleared"));
                if let Some(r) = menu.row_mut("wanted_level") {
                    r.kind = menu::RowKind::Int { value: 0, min: 0, max: 5, step: 1 };
                }
            }
            (PLAYER, "money") => menu.push(self.money_page(g)),
            (PLAYER, "restore_body") => restore_default_body_outfit(g)?,
            (PLAYER, "max_stats") => max_all_stats(g, &mut self.stats_natives.borrow_mut())?,
            (PLAYER, "training_fitness") => menu.push(self.char_extras.training_fitness_page()),

            (MONEY, "fill") => fill_wallet(g)?,
            (MONEY, "set_wallet") => menu.push(self.wallet_set_page(g)),
            (MONEY, "bank_stash") => menu.push(self.char_extras.bank_stash_page()),
            (MONEY, id) => {
                if let Some(&(_, a)) = MONEY_GIFTS.iter().find(|(gid, _)| *gid == id) {
                    give_money(g, a)?;
                }
            }
            (WALLET_SET, id) => {
                if let Some(&(_, p)) = WALLET_SET_PRESETS.iter().find(|(pid, _)| *pid == id) {
                    set_wallet_cash(g, wallet_preset_amount(p))?;
                }
            }

            (VEHICLES, "auto_drive") => menu.push(autodrive::page()),
            (autodrive::PAGE, id) => autodrive::selected(g, menu, id)?,
            (VEHICLES, "repair") => vehicle_quick(g, VehicleQuick::RepairWash)?,
            (VEHICLES, "flip") => vehicle_quick(g, VehicleQuick::Flip)?,
            (VEHICLES, "boost") => vehicle_quick(g, VehicleQuick::Boost)?,
            (VEHICLES, "delete") => delete_current_vehicle(g)?,
            (VEHICLES, "spawn_by_type") => {
                self.vehicles = g.vehicle_models();
                let rows = VEH_GROUPS.iter().map(|&(id, k)| Row::action(TR.t(k)).id(id)).collect();
                menu.push(Page::new(VEH_TYPES, TR.t("vehicles.types_title"), rows).key("vehicle_types"));
            }
            (VEHICLES, "veh_full_catalog") => menu.push(self.veh_extras.catalog_cats_page()),
            (VEHICLES, "veh_spawn_custom") => {
                menu.close();
                veh_extras::prompt_spawn_by_name_or_hash(g, self.warp_spawned)?;
            }
            (VEHICLES, "veh_handling") => menu.push(self.veh_extras.handling_page()),
            (VEHICLES, "garage") => menu.push(Page::new(SAVED_VEHS, TR.t("vehicles.garage"), veh_slot_rows(g)).key("garage")),
            (VEH_TYPES, id) => {
                let Some(cat) = VEH_GROUPS.iter().position(|&(gid, _)| gid == id) else { return Ok(()) };
                self.vehicle_cat = cat;
                let list: Vec<&VehicleModel> = self
                    .vehicles
                    .iter()
                    .filter(|v| is_drivable_vehicle(&v.label()) && (cat == 0 || vehicle_group_index(&v.label()) == cat))
                    .collect();
                self.listed = list.iter().map(|v| v.model).collect();
                let rows = list.iter().map(|v| veh_row(v)).collect();
                menu.push(Page::new(VEH_LIST, TR.t(VEH_GROUPS[cat].1), rows).with_search().key("vehicle_list"));
            }

            (WEAPONS, "repair_wheel") => menu.push(weapon_repair::page(g)?),
            (weapon_repair::PAGE, "repair") => {
                let msg = weapon_repair::repair(g, None)?;
                let _ = g.notify(&msg);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(weapon_repair::page(g)?.rows);
                }
            }
            (WEAPONS, "refill") => refill_ammo(g)?,
            (WEAPONS, "drop") => clear_weapons(g)?,
            (WEAPONS, id) => {
                let Some(cat) = WEAP_GROUPS.iter().position(|&(gid, _)| gid == id) else { return Ok(()) };
                self.weapon_cat = cat;
                if self.weapons.is_empty() {
                    self.weapons = g.weapons();
                }
                let list: Vec<WeaponModel> = self
                    .weapons
                    .iter()
                    .filter(|w| cat == 0 || weapon_group_index(&w.group, &w.label()) == cat)
                    .cloned()
                    .collect();
                let rows = list.iter().map(|w| weap_row(w)).collect();
                self.listed_weapons = list;
                menu.push(Page::new(WEAP_CAT, TR.t(WEAP_GROUPS[cat].1), rows).with_search().key("weapon_list"));
            }

            (CHARACTER, "reset") => {
                if let Some(addr) = self.saved_player_ped.take() {
                    // Back from "Control Nearby Character": switch to the saved own ped.
                    match g.peds().into_iter().find(|p| p.entity().address() == addr) {
                        Some(orig) => {
                            g.switch_player_to(&orig)?;
                            let _ = g.notify(&TR.t("character.back"));
                        }
                        None => {
                            let _ = g.notify(&TR.t("character.own_gone"));
                        }
                    }
                } else {
                    g.restore_player_model()?;
                    let _ = g.notify(&TR.t("character.back"));
                }
            }
            (CHARACTER, "jason") => switch_character(g, CHARACTERS[0].1, CHARACTERS[0].0.into())?,
            (CHARACTER, "spawn_companion") => spawn_companion(g, self.companion)?,
            (CHARACTER, "spawn_prop") => spawn_prop(g, self.prop)?,
            (CHARACTER, "nearest_visible") => switch_to_nearest_visible(g)?,
            (CHARACTER, "warp") => menu.push(self.nearby_characters_page(g, WARP_PEDS, &TR.t("character.warp_title"))?),
            (CHARACTER, "control") => menu.push(self.nearby_characters_page(g, CONTROL_PEDS, &TR.t("character.control_title"))?),
            (CHARACTER, "ped_catalog") => menu.push(self.char_extras.ped_cats_page()),
            (CHARACTER, "wardrobe") => menu.push(self.char_extras.wardrobe_main_page()),
            (CHARACTER, "scenarios") => menu.push(self.char_extras.scenario_cats_page()),
            (CHARACTER, "anim_player") => menu.push(self.char_extras.anim_main_page()),
            (CHARACTER, "save_protection") => menu.push(self.story_flow.save_protection_page(g)),

            (TELEPORT, "waypoint") | (WORLD, "waypoint") => waypoint_teleport(g)?,
            (TELEPORT, "world_pois") => menu.push(self.world_extras.poi_cats_page()),
            (TELEPORT, "presets") => menu.push(
                Page::new(
                    TP_PRESETS,
                    TR.t("teleport.presets"),
                    alloc::vec![Row::action(TR.t("teleport.downtown")).id("downtown").description(TR.t("teleport.downtown_desc"))],
                )
                .key("teleport_presets"),
            ),
            (TELEPORT, id) => {
                let Some(slot) = SLOT_IDS.iter().position(|&s| s == id) else { return Ok(()) };
                let n = format!("{}", slot + 1);
                let title = match g.store().get_vec3(&slot_key(slot)) {
                    Some(p) => TR.f("teleport.slot_saved", &[("slot", &n), ("x", &coord(p.x)), ("y", &coord(p.y)), ("z", &coord(p.z))]),
                    None => TR.f("teleport.slot_empty", &[("slot", &n)]),
                };
                menu.push(
                    Page::new(
                        TP_SLOT_BASE + slot as u32,
                        title,
                        alloc::vec![
                            Row::action(TR.t("teleport.slot_go")).id("go"),
                            Row::action(TR.t("teleport.slot_save")).id("save"),
                            Row::action(TR.t("teleport.slot_clear")).id("clear"),
                        ],
                    )
                    .key(SPOT_PAGE_KEYS[slot]),
                );
            }
            (TP_PRESETS, "downtown") => {
                // The spot is the ground; the player's root goes 1 m above it.
                teleport_to(g, SAFE_SPOT + Vec3::new(0.0, 0.0, 1.0), &TR.t("teleport.place_downtown"))?;
            }
            (page, id) if (TP_SLOT_BASE..TP_SLOT_BASE + 8).contains(&page) => {
                let slot = (page - TP_SLOT_BASE) as usize;
                let key = slot_key(slot);
                let n = format!("{}", slot + 1);
                match id {
                    "go" => {
                        let at = g.store().get_vec3(&key).ok_or(Error::Refused("slot is empty"))?;
                        teleport_to(g, at, &TR.f("teleport.place_slot", &[("slot", &n)]))?;
                    }
                    "save" => {
                        let at = g.player()?.position()?;
                        g.store().set_vec3(&key, at)?;
                        g.store().save()?;
                        let _ = g.notify(&TR.f("teleport.slot_saved_notice", &[("slot", &n), ("x", &coord(at.x)), ("y", &coord(at.y)), ("z", &coord(at.z))]));
                    }
                    "clear" => {
                        let _ = g.store().remove(&key);
                        let _ = g.store().save();
                        let _ = g.notify(&TR.f("teleport.slot_cleared", &[("slot", &n)]));
                    }
                    _ => {}
                }
            }

            (WORLD, "clear_area") => {
                let (v, p) = g.clear_area(CLEAR_RADIUS)?;
                let vehicles = TR.n("world.cleared_vehicles", v as u64, &[]);
                let people = TR.n("world.cleared_people", p as u64, &[]);
                let _ = g.notify(&TR.f("world.cleared", &[("vehicles", &vehicles), ("people", &people)]));
            }
            (WORLD, "skip_mission") => {
                let _ = g.notify(&TR.t(if g.skip_mission()? { "world.skipping_mission" } else { "world.no_mission" }));
            }
            (WORLD, "skip_cutscene") => {
                let _ = g.notify(&TR.t(if g.skip_cutscene()? { "world.cutscene_skipped" } else { "world.no_cutscene" }));
            }
            (WORLD, "props") => menu.push(self.props_page(g)?),
            (WORLD, "ocean_water") => menu.push(self.world_extras.ocean_water_page()),
            (WORLD, "photo_mode") => menu.push(self.world_extras.photo_mode_page()),
            (WORLD, "story_flow") => menu.push(self.story_flow.main_page(g)),
            (WORLD, "sandbox_toys") => menu.push(self.sandbox_props.toys_page()),
            (WORLD, "prop_spawner") => menu.push(self.sandbox_props.prop_spawner_page()),

            (INSPECTOR, "inspector") => inspect(g)?,
            (INSPECTOR, "peds") => inspect_peds(g)?,
            (INSPECTOR, "look") => look(g)?,
            (INSPECTOR, "coords") => {
                let p = g.player()?.position()?;
                let _ = g.notify(&TR.f("debug.coords_now", &[("x", &coord(p.x)), ("y", &coord(p.y)), ("z", &coord(p.z))]));
                viper::log!("coords: {:.1}, {:.1}, {:.1}", p.x, p.y, p.z);
            }

            (SAVED_VEHS, id) => {
                let Some(idx) = SLOT_IDS.iter().position(|&s| s == id) else { return Ok(()) };
                let mut rows = alloc::vec![Row::action(TR.t("garage.save")).id("save").description(TR.t("garage.save_desc"))];
                if veh_slot_get_hash(g, idx).is_some() {
                    rows.push(Row::action(TR.t("garage.spawn")).id("spawn").description(TR.t("garage.spawn_desc")));
                    rows.push(Row::action(TR.t("garage.clear")).id("clear"));
                }
                let title = TR.f("garage.slot_title", &[("slot", &format!("{}", idx + 1))]);
                menu.push(Page::new(VEH_SLOT_BASE + idx as u32, title, rows).key(GARAGE_PAGE_KEYS[idx]));
            }
            (page, id) if (VEH_SLOT_BASE..VEH_SLOT_BASE + 8).contains(&page) => {
                let idx = (page - VEH_SLOT_BASE) as usize;
                match id {
                    "save" => {
                        let me = g.player()?;
                        let car = match me.vehicle()? {
                            Some(v) => v,
                            None => g.nearest_vehicle(8.0).map_err(|_| Error::Refused("enter or stand next to a vehicle first"))?,
                        };
                        let model = car.model()?;
                        if self.vehicles.is_empty() {
                            self.vehicles = g.vehicle_models();
                        }
                        let name = self
                            .vehicles
                            .iter()
                            .find(|v| v.model == model)
                            .map(|v| v.label())
                            .unwrap_or_else(|| format!("0x{:016X}", model.hash()));
                        let _ = g.store().set(&veh_slot_hash_key(idx), model.hash());
                        let _ = g.store().set(&veh_slot_name_key(idx), &name);
                        let _ = g.notify(&TR.f("garage.saved", &[("name", &name), ("slot", &format!("{}", idx + 1))]));
                        menu.close();
                    }
                    "spawn" => {
                        if let Some(h) = veh_slot_get_hash(g, idx) {
                            spawn_vehicle(g, Model::from_hash(h), self.warp_spawned)?;
                            menu.close();
                        }
                    }
                    "clear" => {
                        let _ = g.store().remove(&veh_slot_hash_key(idx));
                        let _ = g.store().remove(&veh_slot_name_key(idx));
                        let _ = g.notify(&TR.f("garage.cleared", &[("slot", &format!("{}", idx + 1))]));
                        menu.close();
                    }
                    _ => {}
                }
            }
            (p, _) if veh_extras::VehExtras::owns_page(p) => self.veh_extras.selected(g, menu, p, id)?,
            (p, _) if story_flow::StoryFlowState::owns_page(p) => self.story_flow.selected(g, menu, p, id)?,
            (p, _) if world_extras::WorldExtras::owns_page(p) => self.world_extras.selected(g, menu, p, id)?,
            (p, _) if char_extras::CharExtras::owns_page(p) => {
                self.char_extras.selected(g, menu, p, id, &self.story_flow)?
            }
            (p, _) if sandbox_props::SandboxPropsState::owns_page(p) => {
                self.sandbox_props.selected(g, menu, p, id)?
            }
            (p, _) if extender_menu::ExtenderMenuState::owns_page(p) => {
                self.extender.selected(g, menu, p, id)?
            }
            _ => {}
        }
        Ok(())
    }

    /// A row of a list built from the game (vehicles, weapons, characters, props) was selected:
    /// `row` is its place in the list just built.
    fn picked(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
        match page {
            weapon_repair::PAGE => {
                let msg = weapon_repair::picked(g, row)?;
                let _ = g.notify(&msg);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(weapon_repair::page(g)?.rows);
                }
            }
            VEH_LIST => {
                if let Some(&model) = self.listed.get(row) {
                    spawn_vehicle(g, model, self.warp_spawned)?;
                    menu.close();
                }
            }
            WEAP_CAT => {
                if let Some(w) = self.listed_weapons.get(row) {
                    equip_weapon(g, w.weapon, w.label(), MENU_AMMO)?;
                    menu.close();
                }
            }
            WARP_PEDS => {
                if let Some(&addr) = self.listed_peds.get(row) {
                    match g.peds().into_iter().find(|p| p.entity().address() == addr) {
                        Some(ped) => {
                            let at = ped.position()? + Vec3::new(1.5, 0.0, 0.5);
                            g.player()?.teleport(at)?;
                            let _ = g.notify(&TR.f("character.warped", &[("name", &character_name(&ped))]));
                            menu.close();
                        }
                        None => {
                            let _ = g.notify(&TR.t("character.gone"));
                        }
                    }
                }
            }
            CONTROL_PEDS => {
                if let Some(&addr) = self.listed_peds.get(row) {
                    match g.peds().into_iter().find(|p| p.entity().address() == addr && is_controllable(p)) {
                        Some(ped) => {
                            if self.saved_player_ped.is_none() {
                                self.saved_player_ped = Some(g.player()?.entity().address());
                            }
                            match g.switch_player_to(&ped) {
                                Ok(()) => {
                                    let _ = g.notify(&TR.f("character.controlling", &[("name", &character_name(&ped))]));
                                    menu.close();
                                }
                                Err(e) => {
                                    let _ = g.notify(&TR.f("character.control_failed", &[("reason", &error_text(&e))]));
                                }
                            }
                        }
                        None => {
                            let _ = g.notify(&TR.t("character.gone"));
                        }
                    }
                }
            }
            PROPS => {
                if let Some(&model) = self.props.get(row) {
                    spawn_prop(g, Some(model))?;
                }
            }
            p if veh_extras::VehExtras::owns_page(p) => {
                self.veh_extras.picked(g, menu, p, row, self.warp_spawned)?
            }
            p if story_flow::StoryFlowState::owns_page(p) => self.story_flow.picked(menu, p, row)?,
            p if world_extras::WorldExtras::owns_page(p) => self.world_extras.picked(g, menu, p, row)?,
            p if char_extras::CharExtras::owns_page(p) => {
                self.char_extras.picked(g, menu, p, row, &self.story_flow)?
            }
            p if sandbox_props::SandboxPropsState::owns_page(p) => {
                self.sandbox_props.picked(g, menu, p, row)?
            }
            p if extender_menu::ExtenderMenuState::owns_page(p) => {
                self.extender.picked(g, menu, p, row)?
            }
            _ => {}
        }
        Ok(())
    }

    /// A toggle row was flipped (the row shows `on` already; an error puts it back).
    fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        if veh_extras::VehExtras::owns_page(page) {
            return self.veh_extras.toggled(g, page, id, on);
        }
        if story_flow::StoryFlowState::owns_page(page) {
            return self.story_flow.toggled(g, page, id, on);
        }
        if world_extras::WorldExtras::owns_page(page) {
            return self.world_extras.toggled(g, page, id, on);
        }
        if char_extras::CharExtras::owns_page(page) {
            return self.char_extras.toggled(g, page, id, on);
        }
        if sandbox_props::SandboxPropsState::owns_page(page) {
            return self.sandbox_props.toggled(g, page, id, on);
        }
        if extender_menu::ExtenderMenuState::owns_page(page) {
            return self.extender.toggled(g, page, id, on);
        }
        let me = g.player()?;
        let label = match (page, id) {
            (PLAYER, "invincible") => {
                me.set_invincible(on)?;
                "player.invincible_state"
            }
            (PLAYER, "never_wanted") => {
                me.never_wanted(on)?;
                set_never_wanted_state(on);
                "player.never_wanted_state"
            }
            (PLAYER, "infinite_ammo") => {
                me.set_infinite_ammo(on)?;
                "player.infinite_ammo_state"
            }
            (WEAPONS, "infinite_ammo") => {
                me.set_infinite_ammo(on)?;
                // Weapons → Infinite Ammo mirrors Player → Infinite Ammo (.no_remember() to avoid
                // double-replay), so sync the canonical `remember.player.infinite_ammo` key here.
                let st = g.store();
                if on {
                    if st.get("nav.main").is_none() {
                        let _ = st.set("nav.main", "");
                    }
                    if st.get("nav.player").is_none() {
                        let _ = st.set("nav.player", "player");
                    }
                    let _ = st.set("menu.experimental", "1");
                    let _ = st.set("remember.player.infinite_ammo", "1");
                } else {
                    st.remove("remember.player.infinite_ammo");
                }
                "player.infinite_ammo_state"
            }
            (PLAYER, "infinite_stamina") => {
                me.set_infinite_stamina(on)?;
                "player.infinite_stamina_state"
            }
            (PLAYER, "fast_run") => {
                me.set_run_speed(if on { FAST_RUN } else { 1.0 })?;
                "player.fast_run_state"
            }
            (PLAYER, "bulletproof") => {
                me.set_proof(DamageType::BULLET, on)?;
                "player.bulletproof_state"
            }
            (PLAYER, "fireproof") => {
                me.set_proof(DamageType::FIRE, on)?;
                "player.fireproof_state"
            }
            (PLAYER, "explosion_proof") => {
                me.set_proof(DamageType::EXPLOSION, on)?;
                "player.explosion_proof_state"
            }
            (PLAYER, "no_fall_damage") => {
                me.set_proof(DamageType::FALL, on)?;
                "player.no_fall_damage_state"
            }
            (PLAYER, "everyone_ignores") => {
                self.everyone_ignores = on;
                let task = on.then(|| {
                    let _ = everyone_ignores_tick(g);
                    g.every(250, |g| {
                        let _ = everyone_ignores_tick(g);
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.everyone_ignores_task, task);
                if !on {
                    let _ = me.set_ignored_by_everyone(false);
                    let _ = me.set_ignored_by_police(never_wanted_state());
                }
                "player.everyone_ignores_state"
            }
            (PLAYER, "infinite_focus") => {
                self.infinite_focus = on;
                let task = on.then(|| start_infinite_focus_task(g, Rc::clone(&self.stats_natives)));
                replace_task(g, &mut self.infinite_focus_task, task);
                "player.infinite_focus_state"
            }
            (PLAYER, "no_hunger") => {
                self.no_hunger = on;
                let task = on.then(|| start_no_hunger_task(g, Rc::clone(&self.stats_natives)));
                replace_task(g, &mut self.no_hunger_task, task);
                "player.no_hunger_state"
            }
            (MONEY, "auto_fill") => {
                self.auto_money = on;
                let task = on.then(|| start_auto_money_task(g));
                replace_task(g, &mut self.auto_money_task, task);
                "money.auto_fill_state"
            }
            (VEHICLES, "invincible") => {
                me.set_vehicle_invincible(on)?;
                "vehicles.invincible_state"
            }
            (VEHICLES, "engine") => {
                with_vehicle(g, |v| v.set_engine_on(on, true, !on))?;
                "vehicles.engine_state"
            }
            (VEHICLES, "power") => {
                self.power = on;
                let task = on.then(|| start_power_task(g));
                replace_task(g, &mut self.power_task, task);
                if !on {
                    let _ = with_vehicle(g, |v| v.set_power_percent(0.0));
                }
                "vehicles.power_state"
            }
            (VEHICLES, "traffic_ram") => {
                self.traffic_ram = on;
                let task = on.then(|| {
                    g.every(33, |g| {
                        let _ = traffic_ram_tick(g);
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.traffic_ram_task, task);
                "vehicles.traffic_ram_state"
            }
            (VEHICLES, "auto_repair") => {
                self.auto_repair_clean = on;
                let task = on.then(|| {
                    let _ = auto_repair_clean_tick(g);
                    g.every(500, |g| {
                        let _ = auto_repair_clean_tick(g);
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.auto_repair_task, task);
                "vehicles.auto_repair_state"
            }
            (VEHICLES, "flight") => {
                self.vehicle_flight = on;
                let task = on.then(|| {
                    g.every(16, |g| {
                        let _ = vehicle_flight_tick(g);
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.vehicle_flight_task, task);
                "vehicles.flight_state"
            }
            (VEHICLES, "warp") => {
                self.warp_spawned = on;
                "vehicles.warp_state"
            }
            (VEHICLES, "auto_drive_mission_markers") => {
                autodrive::set_mission_markers(on);
                // Vehicles → Auto-Drive: Mission Markers mirrors Vehicles → Auto Drive → Mission
                // Markers (.no_remember() to avoid double-replay), so sync the canonical
                // `remember.auto_drive.mission_markers` key in store.txt here.
                let st = g.store();
                if on {
                    st.remove("remember.auto_drive.mission_markers");
                } else {
                    if st.get("nav.main").is_none() {
                        let _ = st.set("nav.main", "");
                    }
                    if st.get("nav.vehicles").is_none() {
                        let _ = st.set("nav.vehicles", "vehicles");
                    }
                    if st.get("nav.auto_drive").is_none() {
                        let _ = st.set("nav.auto_drive", "vehicles\u{1f}auto_drive");
                    }
                    let _ = st.set("remember.auto_drive.mission_markers", "0");
                }
                let _ = st.save();
                let _ = g.notify(if on {
                    "Auto-Drive: Mission Markers ON"
                } else {
                    "Auto-Drive: Mission Markers OFF"
                });
                return Ok(());
            }
            (autodrive::PAGE, id) => {
                autodrive::toggled(id, on);
                return Ok(());
            }
            (VEHICLES, "speed_hud") => {
                self.speed_hud = on;
                let task = on.then(|| start_speed_hud_task(g, Rc::clone(&self.speed_hud_sub)));
                replace_task(g, &mut self.speed_hud_task, task);
                if !on {
                    clear_speed_hud_subtitle(g, &self.speed_hud_sub);
                }
                let _ = g.notify(if on { "Speed & Engine HUD: ON" } else { "Speed & Engine HUD: OFF" });
                return Ok(());
            }
            (WEAPONS, "max_accuracy") => {
                self.max_accuracy = on;
                if on {
                    me.set_accuracy(100)?;
                } else {
                    let _ = me.set_accuracy(60);
                }
                let task = on.then(|| {
                    g.every(2000, |g| {
                        if let Ok(me) = g.player() {
                            let _ = me.set_accuracy(100);
                        }
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.max_accuracy_task, task);
                "weapons.max_accuracy_state"
            }
            (WORLD, "freeze_time") => {
                g.freeze_clock(on);
                self.freeze_time = on;
                "world.freeze_time_state"
            }
            (WORLD, "skip_checkpoint") => {
                let _ = g.set_always_offer_skip_checkpoint(on);
                self.skip_checkpoint = on;
                let task = on.then(|| {
                    g.every(2000, |g| {
                        let _ = g.set_always_offer_skip_checkpoint(true);
                        Ok(viper::Flow::Continue)
                    })
                });
                replace_task(g, &mut self.skip_task, task);
                "world.skip_checkpoint_state"
            }
            (WORLD, "clock_hud") => {
                self.clock_hud = on;
                let task = on.then(|| start_clock_hud_task(g, self.clock_hud_24h));
                replace_task(g, &mut self.clock_hud_task, task);
                if !on {
                    let _ = g.clear_help_text();
                    let _ = g.notify(&TR.t("world.clock_hud_off"));
                }
                return Ok(());
            }
            (WORLD, "clock_24h") => {
                self.clock_hud_24h = on;
                if self.clock_hud {
                    let task = Some(start_clock_hud_task(g, on));
                    replace_task(g, &mut self.clock_hud_task, task);
                } else {
                    let _ = g.notify(&TR.t(if on { "world.clock_24h_on" } else { "world.clock_24h_off" }));
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        let _ = g.notify(&toggled(label, on));
        Ok(())
    }

    /// A number or choice row changed (the row shows `value` already; an error puts it back).
    fn changed(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str, value: RowValue) -> Result<()> {
        if page == autodrive::PAGE {
            autodrive::changed(id, value);
            autodrive::refresh(menu);
            return Ok(());
        }
        if veh_extras::VehExtras::owns_page(page) {
            return self.veh_extras.changed(g, menu, page, id, value);
        }
        if world_extras::WorldExtras::owns_page(page) {
            return self.world_extras.changed(g, page, id, value);
        }
        if char_extras::CharExtras::owns_page(page) {
            return self.char_extras.changed(g, page, id, value);
        }
        match (page, id, value) {
            (PLAYER, "wanted_level", RowValue::Int(n)) => {
                let level = n.clamp(0, 5) as u32;
                let me = g.player()?;
                if level == 0 {
                    me.clear_wanted_level()?;
                } else {
                    me.set_wanted_level(level)?;
                }
                let _ = g.notify(&TR.f("player.wanted_level_set", &[("level", &format!("{level}"))]));
            }
            (PLAYER, "relationship", RowValue::List(i)) => self.set_relationship(g, i)?,
            (PLAYER, "criminal", RowValue::List(i)) => self.set_criminal(g, i)?,
            (MONEY, "pocket_cap", RowValue::List(i)) => {
                let cap = *POCKET_CAPS.get(i).ok_or(Error::InvalidArgument("no such cap"))?;
                if let Err(e) = self.pocket_cap.choose(cap) {
                    let _ = g.notify(&TR.f("money.cap_not_applied", &[("reason", &error_text(&e))]));
                } else {
                    let _ = g.notify(&TR.f("money.cap_set", &[("cap", &pocket_cap_label(cap))]));
                }
            }
            (WORLD, "time_of_day", RowValue::List(i)) => {
                let &(key, hour) = TIMES.get(i).ok_or(Error::InvalidArgument("no such time"))?;
                g.set_clock(hour, 0)?;
                let _ = g.notify(&TR.f("world.time_set", &[("name", &TR.t(key)), ("hour", &format!("{hour}"))]));
            }
            (WORLD, "weather", RowValue::List(0)) => {
                g.clear_weather();
                let _ = g.notify(&TR.t("world.weather_now_natural"));
            }
            (WORLD, "weather", RowValue::List(i)) => {
                let &(hash, name) = self.weather.get(i - 1).ok_or(Error::InvalidArgument("no such weather"))?;
                g.set_weather(hash)?;
                let _ = g.notify(&TR.f("world.weather_set", &[("weather", name)]));
            }
            (WORLD, "game_speed", RowValue::Float(v)) => {
                let scale = (v < 1.0 - GAME_SPEED_STEP / 2.0).then_some(v as f32);
                g.set_slow_motion(scale)?;
                let _ = g.notify(&TR.f("world.game_speed_set", &[("speed", &format!("{v:.1}"))]));
            }
            (WORLD, "clock_speed", RowValue::List(i)) => {
                let ms = *CLOCK_PRESETS.get(i).ok_or(Error::InvalidArgument("no such speed"))?;
                match ms {
                    Some(v) => g.set_minute_length(v)?,
                    None => g.reset_minute_length(),
                }
                self.clock_minute_ms = ms;
                let _ = g.notify(&TR.f("world.clock_speed_set", &[("speed", &clock_speed_label(ms))]));
            }
            _ => {}
        }
        Ok(())
    }
}

/// A relationship tier's name ("3/4 - Crazy in Love") in the player's language.
fn relationship_label(level: RelationshipLevel) -> String {
    match level.level() {
        1 => TR.t("relationship.level_1"),
        2 => TR.t("relationship.level_2"),
        3 => TR.t("relationship.level_3"),
        4 => TR.t("relationship.level_4"),
        _ => level.label().into(),
    }
}

/// A criminal profile tier's name ("1/4 - Psycho") in the player's language.
fn criminal_label(status: CriminalStatus) -> String {
    match status.level() {
        1 => TR.t("criminal.level_1"),
        2 => TR.t("criminal.level_2"),
        3 => TR.t("criminal.level_3"),
        4 => TR.t("criminal.level_4"),
        _ => status.label().into(),
    }
}

struct SharedTrainer(Rc<RefCell<Trainer>>);

impl MenuHandler for SharedTrainer {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        self.0.borrow_mut().open(g)
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        self.0.borrow_mut().event(g, menu, event)
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        self.0.borrow_mut().tick(g, menu);
    }

    fn remember(&self) -> bool {
        true
    }
}

impl MenuHandler for Trainer {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        let mut page = Self::main_page(g);
        if !viper::host::cheats_allowed() {
            // A multiplayer server without cheats: the cheat categories say so.
            let off = cheats_off();
            for row in page.rows.iter_mut().filter(|r| {
                !matches!(
                    r.id,
                    Some("debug" | "extender" | "auto_load" | "unlock_exp" | "save_settings" | "version")
                )
            }) {
                row.description = off.clone();
            }
        }
        Ok(page)
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        if is_cheat_event(&event, menu) && cheats_blocked(g) {
            return match event {
                // The row goes back to what it was.
                Event::Toggled { .. } | Event::Changed { .. } => Err(Error::Refused("cheats are off on this multiplayer server")),
                _ => Ok(()),
            };
        }
        let id = event.row_id(menu);
        match (event, id) {
            (Event::Toggled { page: MAIN, on, .. }, Some("auto_load")) => {
                let _ = g.store().set("menu.auto_load", if on { "1" } else { "0" });
                let _ = g.store().save();
                let _ = g.notify(if on {
                    "Auto-Load on Startup: ON (saved toggles & EXP settings restore on start)"
                } else {
                    "Auto-Load on Startup: OFF (saved settings kept, not auto-applied)"
                });
                Ok(())
            }
            (Event::Toggled { page: MAIN, on, .. }, Some("unlock_exp")) => {
                menu.set_experimental(on);
                let _ = g.store().set("menu.experimental", if on { "1" } else { "0" });
                let _ = g.store().save();
                let _ = g.notify(if on {
                    "Experimental (EXP) rows: UNLOCKED (saved across restarts)"
                } else {
                    "Experimental (EXP) rows: LOCKED"
                });
                Ok(())
            }
            (Event::Selected { page, .. }, Some(id)) => self.selected(g, menu, page, id),
            (Event::Selected { page, row }, None) => self.picked(g, menu, page, row),
            (Event::Toggled { page, on, .. }, Some(id)) => self.toggled(g, page, id, on),
            (Event::Changed { page, value, .. }, Some(id)) => self.changed(g, menu, page, id, value),
            (Event::Search { page: VEH_LIST, text }, _) => {
                let list: Vec<&VehicleModel> = catalog::search(&self.vehicles, &text)
                    .into_iter()
                    .filter(|v| {
                        is_drivable_vehicle(&v.label()) && (self.vehicle_cat == 0 || vehicle_group_index(&v.label()) == self.vehicle_cat)
                    })
                    .collect();
                self.listed = list.iter().map(|v| v.model).collect();
                if let Some(p) = menu.page_mut() {
                    p.set_rows(list.iter().map(|v| veh_row(v)).collect());
                }
                Ok(())
            }
            (Event::Search { page: WEAP_CAT, text }, _) => {
                let list: Vec<WeaponModel> = catalog::search_weapons(&self.weapons, &text)
                    .into_iter()
                    .filter(|w| self.weapon_cat == 0 || weapon_group_index(&w.group, &w.label()) == self.weapon_cat)
                    .cloned()
                    .collect();
                let rows = list.iter().map(|w| weap_row(w)).collect();
                self.listed_weapons = list;
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
                Ok(())
            }
            (Event::Search { page, text }, _) if veh_extras::VehExtras::owns_page(page) => {
                self.veh_extras.search(menu, page, &text)
            }
            (Event::Search { page, text }, _) if story_flow::StoryFlowState::owns_page(page) => {
                self.story_flow.search(menu, page, &text)
            }
            (Event::Search { page, text }, _) if world_extras::WorldExtras::owns_page(page) => {
                self.world_extras.search(menu, page, &text)
            }
            (Event::Search { page, text }, _) if char_extras::CharExtras::owns_page(page) => {
                self.char_extras.search(menu, page, &text)
            }
            (Event::Search { page, text }, _) if sandbox_props::SandboxPropsState::owns_page(page) => {
                self.sandbox_props.search(menu, page, &text)
            }
            _ => Ok(()),
        }
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        self.extender.tick(g, menu);
        if menu.page().is_some_and(|p| p.id == MAIN) {
            let exp_on = menu.experimental();
            if let Some(r) = menu.row_mut("unlock_exp") {
                if r.kind != menu::RowKind::Toggle(exp_on) {
                    r.kind = menu::RowKind::Toggle(exp_on);
                }
            }
        }
    }

    fn remember(&self) -> bool {
        true
    }
}

/// Gives the player `amount` cash. A full wallet is reported as a notification rather than an
/// error.
fn give_money(g: &Game<'_>, amount: u32) -> Result<()> {
    match g.player()?.give_cash(amount) {
        Ok(()) => {
            let _ = g.notify(&TR.f(
                "money.added",
                &[("amount", &dollars(amount)), ("cap", &pocket_cap_label(current_wallet_cap()))],
            ));
            Ok(())
        }
        Err(Error::Refused(_)) => {
            let _ = g.notify(&TR.t("money.wallet_full"));
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Formats a whole-dollar amount as `$1,234,567`.
fn dollars(amount: u32) -> String {
    let digits = format!("{amount}");
    let mut out = String::from("$");
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod speed_hud_tests {
    use super::{format_speed_engine_hud, is_migrated_exp_key, MOD_VERSION};

    #[test]
    fn speed_engine_hud_formats_cleanly() {
        assert_eq!(format_speed_engine_hud(0.0, false), "0 MPH  |  0 KM/H  |  Engine: OFF");
        assert_eq!(format_speed_engine_hud(-5.0, true), "0 MPH  |  0 KM/H  |  Engine: ON");
        assert_eq!(format_speed_engine_hud(f32::NAN, false), "0 MPH  |  0 KM/H  |  Engine: OFF");
        // 17.8816 m/s = 40.0 mph = 64.37 km/h -> 40 MPH | 64 KM/H
        assert_eq!(format_speed_engine_hud(17.8816, true), "40 MPH  |  64 KM/H  |  Engine: ON");
        // 30.0 m/s = 67.1 mph = 108.0 km/h -> 67 MPH | 108 KM/H
        assert_eq!(format_speed_engine_hud(30.0, true), "67 MPH  |  108 KM/H  |  Engine: ON");
    }

    #[test]
    fn mod_version_matches_cargo_pkg_version() {
        assert_eq!(MOD_VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!MOD_VERSION.is_empty());
    }

    #[test]
    fn migrated_exp_keys_are_recognized() {
        assert!(is_migrated_exp_key("player.infinite_ammo"));
        assert!(is_migrated_exp_key("player.infinite_stamina"));
        assert!(is_migrated_exp_key("weapons.max_accuracy"));
        assert!(is_migrated_exp_key("auto_drive.smart_mode"));
        assert!(!is_migrated_exp_key("player.invincible"));
        assert!(!is_migrated_exp_key("vehicles.warp"));
    }
}
