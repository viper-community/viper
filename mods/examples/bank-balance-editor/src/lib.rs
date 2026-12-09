//! Bank Balance Editor (`bank-balance-editor` v0.1.3): edit Jason's & Lucia's bank account
//! balance to any exact amount (beyond the $20,000 cash wallet cap), raise the $20,000 pocket
//! cash cap itself, plus cash wallet top-up, safehouse stash balance editor, and currency/stat
//! diagnostic tools.
//!
//! ## Pocket cash cap (v0.1.2)
//! The $20,000 wallet cap is data, not code: the `CURRENCY_CASH` item definition (the record
//! `ItemDef_Find`, RVA `0x00B1_ED80`, returns from the registry at RVA `0x0ABB_75A0`) carries a
//! table of per-location limits at `+0x40` (`{i64 max, u32 location}` x `u16` count at `+0x48`),
//! read by the inventory's placement code (`sub_142EB6BB0`). The wallet's entry is location
//! `0xF824_8DC6` = 20000 (the only 20000 in the table). Raising that value lets the wallet take
//! more cash (live check 2026-12-09: wallet full at $20,000, entry raised, +$5,000 accepted ->
//! $25,000). The mod rewrites only that one value, only when it still holds the game's 20000 or a
//! value this mod wrote, and puts 20000 back when the cap is set to the game's again or the mod
//! unloads. Since v0.1.3 the periodic re-apply only raises the cap (and unload restores only this
//! mod's own value), so it coexists with the F4 trainer's Pocket Cash Cap: the higher one wins.
//!
//! ## How GTA VI Stores Bank Balance (1.0.2.1)
//! GTA VI stores cash, bank account, and stash balances as `CURRENCY_CASH` (`0x7C40_7083`)
//! inside the protagonist's inventory (`INVENTORY_GET`, RVA `0x050A_B0D0`) under distinct
//! inventory slot hashes:
//! - Wallet cash (`CashBal`, capped at `$20,000`): slot `0x96F2_DE61`
//! - Bank account primary (`AccBal`): slot `0x545A_A73A`
//! - Bank account secondary (`AccBal` telemetry): slot `0x0606_76CB`
//! - Bank account alt (`0x140B7C940` sum): slot `0x3CC9_BCDC`
//! - Bank account alt 2 (`0x145A820C0` sum): slot `0x54A4_FBDB`
//! - Stash cash (`StashBal`): slot `0xA176_8710`
//!
//! Default menu key: **F10** (rebindable in VIper's Key Bindings tab or
//! `mods/viper_bank_balance_editor.toml`).

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::stats::Stat;
use viper::{Error, Flow, Game, Key, Mod, Model, Result};

viper::register!(register);

const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

const MAX_BANK_AMOUNT: i64 = 2_000_000_000;

const PAGE_MAIN: u32 = 0;
const PAGE_DIAG: u32 = 1;

const ROW_TARGET: usize = 0;
const ROW_ADD_100K: usize = 1;
const ROW_ADD_1M: usize = 2;
const ROW_ADD_10M: usize = 3;
const ROW_ADD_100M: usize = 4;
const ROW_SET_EXACT: usize = 5;
const ROW_ZERO_BANK: usize = 6;
const ROW_WALLET_TOPUP: usize = 7;
const ROW_POCKET_CAP: usize = 8;
const ROW_STASH_ADD_100K: usize = 9;
const ROW_STASH_SET_EXACT: usize = 10;
const ROW_DIAG_SUBMENU: usize = 11;

/// Pocket cash caps the menu cycles through; the first is the game's own.
const POCKET_CAPS: [i64; 5] = [20_000, 100_000, 1_000_000, 10_000_000, 100_000_000];
/// Setting key (`mods\viper_bank_balance_editor\settings.toml`) holding the chosen cap.
const SETTING_POCKET_CAP: &str = "pocket_cash_cap";
/// How often the chosen cap is re-applied (the item data can be reloaded).
const POCKET_CAP_REAPPLY_MS: u64 = 5_000;

const DIAG_LOG_SLOTS: usize = 0;
const DIAG_PROBE_STAT: usize = 1;
const DIAG_SET_STAT_INT: usize = 2;

/// Low-level GTA VI 1.0.2.1 inventory currency slot & CStatsMgr bindings.
mod engine {
    use core::ptr;
    use viper::commands::Args;
    use viper::{Error, Game, Result};

    // Currency item definition hash: joaat("CURRENCY_CASH")
    pub const CURRENCY_CASH: u32 = 0x7C40_7083;

    // Verified CURRENCY_CASH inventory slot hashes (1.0.2.1)
    pub const SLOT_BANK_PRIMARY: u32 = 0x545A_A73A;
    pub const SLOT_BANK_SECONDARY: u32 = 0x0606_76CB;
    pub const SLOT_BANK_ALT: u32 = 0x3CC9_BCDC;
    pub const SLOT_BANK_ALT2: u32 = 0x54A4_FBDB;
    pub const SLOT_WALLET_CASH: u32 = 0x96F2_DE61;
    pub const SLOT_STASH_CASH: u32 = 0xA176_8710;

    pub const BANK_SLOTS: [u32; 4] = [
        SLOT_BANK_PRIMARY,
        SLOT_BANK_SECONDARY,
        SLOT_BANK_ALT,
        SLOT_BANK_ALT2,
    ];

    // Entity / Inventory RVAs (game_scarlett_master.exe 1.0.2.1)
    const RVA_LOCAL_PLAYER_PED: usize = 0x0AB5_6E38;
    const RVA_SCRIPT_HANDLE_TO_ENTITY: usize = 0x0035_0170;
    const RVA_INVENTORY_GET: usize = 0x050A_B0D0;
    const RVA_INV_SLOT_ITEM_COUNT: usize = 0x00B1_EF00;
    const RVA_INV_IS_UNIFIED_CURRENCY: usize = 0x00B7_CB20;
    const RVA_SLOT_REGISTRY_FIND: usize = 0x0333_8D40;
    const RVA_INV_BEGIN_TXN: usize = 0x02EC_2410;
    const RVA_INV_FIND_PLACEMENTS_ADD: usize = 0x008F_8C70;
    const RVA_INV_FIND_PLACEMENTS_REMOVE: usize = 0x02EC_22C0;
    const RVA_INV_ADD_OP_CTOR: usize = 0x02EB_A520;
    const RVA_INV_TXN_ADD: usize = 0x015A_4F20;
    const RVA_INV_ADD_OP_DTOR: usize = 0x00BF_E920;
    const RVA_INV_TXN_REMOVE: usize = 0x01D8_2990;
    const RVA_INV_SUBMIT_TXN: usize = 0x00DA_ABA0;
    const RVA_GAME_FREE: usize = 0x04D9_C130;
    const RVA_INV_TXN_NONE: usize = 0x0AB3_CD80;
    const RVA_ZERO_GUID: usize = 0x0ABB_6900;

    // CStatsMgr direct setters & script lock (1.0.2.1)
    const RVA_LOCK_ENTER: usize = 0x0000_4B40;
    const RVA_LOCK_LEAVE: usize = 0x04D9_DAB0;
    const RVA_SCRIPT_LOCK: usize = 0x0AAD_44E0;
    const RVA_PARSE_STAT_ID: usize = 0x00CA_35D0;
    const RVA_CSTATSMGR_SET_INT: usize = 0x0332_F990;

    // Item definition registry (pinned in viper-layout as ITEMDEF_REGISTRY / ITEMDEF_FIND).
    const RVA_ITEMDEF_REGISTRY: usize = 0x0ABB_75A0;
    const RVA_ITEMDEF_FIND: usize = 0x00B1_ED80;
    const ITEMDEF_REC_HASH: usize = 0x08;
    const ITEMDEF_REC_LIMITS: usize = 0x40;
    const ITEMDEF_REC_LIMIT_COUNT: usize = 0x48;
    const ITEMDEF_LIMIT_STRIDE: usize = 0x10;
    const ITEMDEF_LIMIT_KEY: usize = 0x08;
    /// Location key of the cash wallet's entry in `CURRENCY_CASH`'s limit table.
    pub const WALLET_LIMIT_KEY: u32 = 0xF824_8DC6;
    /// The game's own wallet cap.
    pub const GAME_WALLET_CAP: i64 = 20_000;

    // Native hash: VI_GET_SECONDARY_PLAYER_PED
    const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;

    const ENTITY_ID_OFFSET: usize = 0x9C;
    const ENTITY_ARCHETYPE_OFFSET: usize = 0x20;
    const ARCHETYPE_MODEL_HASH_OFFSET: usize = 0x60;
    const INV_TXN_OBJECT_OFFSET: usize = 0x198;
    const TXN_OP_COUNT_OFFSET: usize = 0x16C;

    const ITEM_ADD_REASON: u32 = 0xBC94_03C8;
    const ITEM_REMOVE_REASON: u32 = 0x3B8F_078A;

    const REMOVE_OP_SIZE: usize = 0x40;
    const REMOVE_OP_REASON: usize = 0x10;
    const REMOVE_OP_KEY: usize = 0x18;
    const REMOVE_OP_COUNT: usize = 0x28;
    const REMOVE_OP_HASH: usize = 0x30;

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

    // Inventory_AddItemsByHash allocates 552 (0x228) bytes on stack for AddOp (size 0x1E8).
    #[repr(C, align(16))]
    struct AddOpBuf([u8; 0x240]);

    #[repr(C, align(16))]
    struct RemoveOpBuf([u8; REMOVE_OP_SIZE]);

    #[repr(C, align(16))]
    struct Guid16([u8; 16]);

    pub struct ProtagonistInv {
        pub label: &'static str,
        pub inv: usize,
    }

    fn label_for_model_hash(hash: u64) -> &'static str {
        if hash == super::JASON_MODEL.hash() {
            "Jason"
        } else if hash == super::LUCIA_MODEL.hash() {
            "Lucia"
        } else {
            "Player"
        }
    }

    unsafe fn inventory_for_ped(ped: usize) -> Option<ProtagonistInv> {
        if !plausible(ped) {
            return None;
        }
        let entity_id = ptr::read_unaligned((ped + ENTITY_ID_OFFSET) as *const u32);
        if entity_id == 0 {
            return None;
        }
        let inv_get: extern "C" fn(u32) -> usize = core::mem::transmute(addr(RVA_INVENTORY_GET));
        let inv = inv_get(entity_id);
        if !plausible(inv) {
            return None;
        }
        let arch = ptr::read_unaligned((ped + ENTITY_ARCHETYPE_OFFSET) as *const usize);
        let model_hash = if plausible(arch) {
            ptr::read_unaligned((arch + ARCHETYPE_MODEL_HASH_OFFSET) as *const u64)
        } else {
            0
        };
        Some(ProtagonistInv {
            label: label_for_model_hash(model_hash),
            inv,
        })
    }

    /// Returns the active player's inventory (Jason or Lucia).
    pub fn active_inventory() -> Option<ProtagonistInv> {
        unsafe {
            let ped = ptr::read_unaligned(addr(RVA_LOCAL_PLAYER_PED) as *const usize);
            inventory_for_ped(ped)
        }
    }

    /// Returns the secondary protagonist's inventory if they are currently spawned in the world.
    pub fn secondary_inventory(g: &Game<'_>) -> Option<ProtagonistInv> {
        unsafe {
            let res = g.call_by_hash(NATIVE_VI_GET_SECONDARY_PLAYER_PED, &Args::new(), 2)?;
            let h = res.handle();
            let raw_handle: [u64; 2] = h.0;
            if raw_handle[0] == 0 && raw_handle[1] == 0 {
                return None;
            }
            let to_entity: extern "C" fn(*const [u64; 2]) -> usize =
                core::mem::transmute(addr(RVA_SCRIPT_HANDLE_TO_ENTITY));
            let ped = to_entity(&raw_handle);
            let active_ped = ptr::read_unaligned(addr(RVA_LOCAL_PLAYER_PED) as *const usize);
            if !plausible(ped) || ped == active_ped {
                return None;
            }
            inventory_for_ped(ped)
        }
    }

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

    /// Sets the wallet cap. Refused when the current value is neither the game's 20000 nor one of
    /// `ours` (a game version with other data: leave it alone).
    pub fn set_wallet_cap(cap: i64, ours: &[i64]) -> Result<i64> {
        let e = wallet_cap_slot().ok_or(Error::NotFound)?;
        unsafe {
            let cur = ptr::read_unaligned(e as *const i64);
            if cur == cap {
                return Ok(cur);
            }
            if cur != GAME_WALLET_CAP && !ours.contains(&cur) {
                viper::log!("bank-balance-editor: wallet cap entry holds {cur}, not 20000; not touched");
                return Err(Error::Refused("unexpected wallet cap data (other game version?)"));
            }
            ptr::write_unaligned(e as *mut i64, cap);
            Ok(cur)
        }
    }

    /// Returns `true` when this inventory uses unified currency (`sub_140B7CB20`), where
    /// `AccBal` is stored in `SLOT_WALLET_CASH` (`0x96F2_DE61`) and `CashBal` is 0.
    pub fn is_unified_currency(inv: usize) -> bool {
        if !plausible(inv) {
            return false;
        }
        unsafe {
            let f: extern "C" fn(usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_IS_UNIFIED_CURRENCY));
            f(inv) != 0
        }
    }

    /// Reads the `CURRENCY_CASH` balance in a specific inventory slot.
    pub fn read_slot_balance(inv: usize, slot_hash: u32) -> i64 {
        if !plausible(inv) {
            return 0;
        }
        unsafe {
            let f: extern "C" fn(usize, u32, u32) -> i64 =
                core::mem::transmute(addr(RVA_INV_SLOT_ITEM_COUNT));
            f(inv, CURRENCY_CASH, slot_hash)
        }
    }

    /// Total bank account balance across all bank slots (or `SLOT_WALLET_CASH` in unified mode,
    /// matching `sub_142ECAD00`).
    pub fn read_bank_balance(inv: usize) -> i64 {
        if is_unified_currency(inv) {
            return read_slot_balance(inv, SLOT_WALLET_CASH);
        }
        let mut total: i64 = 0;
        for &slot in &BANK_SLOTS {
            total = total.saturating_add(read_slot_balance(inv, slot));
        }
        total
    }

    /// Resolves the transaction target object (`*(inv + 0x198)`, falling back to `inv`).
    unsafe fn resolve_txn_obj(inv: usize) -> usize {
        let q = ptr::read_unaligned((inv + INV_TXN_OBJECT_OFFSET) as *const usize);
        if plausible(q) { q } else { inv }
    }

    /// Queues an inventory transaction adding up to `amount` of `CURRENCY_CASH` into `slot_hash`.
    /// Returns the actual queued deposit amount on success.
    pub fn add_currency_to_slot(inv: usize, slot_hash: u32, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        if !plausible(inv) {
            return Err(Error::NoInventory);
        }
        unsafe {
            let txn_obj = resolve_txn_obj(inv);
            let unified = is_unified_currency(inv);

            let find_slot: extern "C" fn(u32) -> usize =
                core::mem::transmute(addr(RVA_SLOT_REGISTRY_FIND));
            let slot_ptr = find_slot(slot_hash);
            if !plausible(slot_ptr) {
                viper::log!(
                    "bank-balance-editor: add_currency_to_slot FAILED (slot not found) inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount
                );
                return Err(Error::NotFound);
            }

            let begin_txn: extern "C" fn(usize, u32, u8) -> usize =
                core::mem::transmute(addr(RVA_INV_BEGIN_TXN));
            let mut txn = begin_txn(txn_obj, ITEM_ADD_REASON, 0);
            if !plausible(txn) {
                viper::log!(
                    "bank-balance-editor: add_currency_to_slot FAILED (begin_txn null) inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount
                );
                return Err(Error::Refused("failed to begin inventory transaction"));
            }

            let mut placements = PlacementVec::new();
            placements.init_inline();

            let find_add: extern "C" fn(usize, u32, i64, *mut PlacementVec, usize, usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_FIND_PLACEMENTS_ADD));
            let ok = find_add(txn_obj, CURRENCY_CASH, amount, &mut placements, slot_ptr, 0);

            let p0_summary = if placements.count > 0 && !placements.data.is_null() {
                Some(*placements.data)
            } else {
                None
            };

            let mut queued_amount: i64 = 0;
            let mut txn_add_ok: u32 = 0;

            if ok != 0 && placements.count > 0 && !placements.data.is_null() {
                let add_op_ctor: extern "C" fn(
                    *mut u8,
                    u32,
                    i64,
                    *const Placement,
                    u32,
                    u8,
                    u32,
                    *const Guid16,
                    u64,
                    u8,
                ) = core::mem::transmute(addr(RVA_INV_ADD_OP_CTOR));
                let txn_add: extern "C" fn(usize, *mut u8, u8) -> u8 =
                    core::mem::transmute(addr(RVA_INV_TXN_ADD));
                let add_op_dtor: extern "C" fn(*mut u8) =
                    core::mem::transmute(addr(RVA_INV_ADD_OP_DTOR));

                let zero_guid = Guid16(ptr::read_unaligned(addr(RVA_ZERO_GUID) as *const [u8; 16]));
                let n = placements.count as usize;
                for i in 0..n {
                    let p = placements.data.add(i);
                    let entry = *p;
                    if entry.slot_id == 0
                        || entry.key_lo == 0
                        || entry.key_hi == 0
                        || entry.amount <= 0
                    {
                        continue;
                    }
                    let mut op = AddOpBuf([0u8; 0x240]);
                    add_op_ctor(
                        op.0.as_mut_ptr(),
                        CURRENCY_CASH,
                        entry.amount,
                        p,
                        entry.slot_id,
                        0,
                        ITEM_ADD_REASON,
                        &zero_guid,
                        0,
                        1,
                    );
                    if txn_add(txn, op.0.as_mut_ptr(), 0) != 0 {
                        txn_add_ok += 1;
                        queued_amount = queued_amount.saturating_add(entry.amount);
                    }
                    add_op_dtor(op.0.as_mut_ptr());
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

            let p_count = placements.count;
            let p_data = placements.data as usize;
            placements.cleanup();

            if op_count > 0 && out_txn_id != none_id {
                Ok(queued_amount)
            } else {
                if let Some(p0) = p0_summary {
                    viper::log!(
                        "bank-balance-editor: add_currency_to_slot REFUSED inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={} ok={} placements.count={} placements.data=0x{:X} p0=(slot_id=0x{:08X} key={:016X}:{:016X} item={:016X}:{:016X} amt={}) txn_add_ok={} op_count={} out_txn_id=0x{:08X} none_id=0x{:08X}",
                        inv, txn_obj, unified, slot_hash, slot_ptr, amount, ok, p_count, p_data,
                        p0.slot_id, p0.key_lo, p0.key_hi, p0.item_key_lo, p0.item_key_hi, p0.amount,
                        txn_add_ok, op_count, out_txn_id, none_id
                    );
                } else {
                    viper::log!(
                        "bank-balance-editor: add_currency_to_slot REFUSED inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={} ok={} placements.count={} placements.data=0x{:X} p0=none txn_add_ok={} op_count={} out_txn_id=0x{:08X} none_id=0x{:08X}",
                        inv, txn_obj, unified, slot_hash, slot_ptr, amount, ok, p_count, p_data,
                        txn_add_ok, op_count, out_txn_id, none_id
                    );
                }
                Err(Error::Refused("slot refused currency deposit"))
            }
        }
    }

    /// Deposits `amount` of `CURRENCY_CASH` into the protagonist's bank account, trying all
    /// verified bank slots in order (or `SLOT_WALLET_CASH` when unified currency mode is active).
    pub fn add_currency_to_bank(inv: usize, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        if is_unified_currency(inv) {
            return add_currency_to_slot(inv, SLOT_WALLET_CASH, amount);
        }
        let mut remaining = amount;
        let mut added: i64 = 0;
        let mut last_err = Error::Refused("slot refused currency deposit");
        for &slot in &BANK_SLOTS {
            if remaining <= 0 {
                break;
            }
            match add_currency_to_slot(inv, slot, remaining) {
                Ok(n) if n > 0 => {
                    added = added.saturating_add(n);
                    remaining = remaining.saturating_sub(n);
                    if slot != SLOT_BANK_PRIMARY {
                        viper::log!(
                            "bank-balance-editor: bank deposit fell back to slot 0x{:08X} (+{})",
                            slot, n
                        );
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    last_err = e;
                }
            }
        }
        if added > 0 {
            Ok(added)
        } else {
            Err(last_err)
        }
    }

    /// Queues an inventory transaction removing up to `amount` of `CURRENCY_CASH` from `slot_hash`.
    /// Returns the actual queued withdrawal amount on success.
    pub fn remove_currency_from_slot(inv: usize, slot_hash: u32, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        if !plausible(inv) {
            return Err(Error::NoInventory);
        }
        unsafe {
            let txn_obj = resolve_txn_obj(inv);
            let unified = is_unified_currency(inv);

            let find_slot: extern "C" fn(u32) -> usize =
                core::mem::transmute(addr(RVA_SLOT_REGISTRY_FIND));
            let slot_ptr = find_slot(slot_hash);
            if !plausible(slot_ptr) {
                viper::log!(
                    "bank-balance-editor: remove_currency_from_slot FAILED (slot not found) inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount
                );
                return Err(Error::NotFound);
            }

            let mut placements = PlacementVec::new();
            placements.init_inline();

            let find_rem: extern "C" fn(usize, u32, i64, *mut PlacementVec, usize, usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_FIND_PLACEMENTS_REMOVE));
            let ok = find_rem(txn_obj, CURRENCY_CASH, amount, &mut placements, slot_ptr, 0);
            if ok == 0 || placements.count == 0 || placements.data.is_null() {
                let p_count = placements.count;
                let p_data = placements.data as usize;
                placements.cleanup();
                viper::log!(
                    "bank-balance-editor: remove_currency_from_slot REFUSED (no placements) inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={} ok={} placements.count={} placements.data=0x{:X}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount, ok, p_count, p_data
                );
                return Err(Error::Refused("no currency found in slot to withdraw"));
            }

            let p0 = *placements.data;

            let begin_txn: extern "C" fn(usize, u32, u8) -> usize =
                core::mem::transmute(addr(RVA_INV_BEGIN_TXN));
            let mut txn = begin_txn(txn_obj, ITEM_REMOVE_REASON, 0);
            if !plausible(txn) {
                placements.cleanup();
                viper::log!(
                    "bank-balance-editor: remove_currency_from_slot FAILED (begin_txn null) inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount
                );
                return Err(Error::Refused("failed to begin withdraw transaction"));
            }

            let txn_remove: extern "C" fn(usize, *mut u8, u8) -> u8 =
                core::mem::transmute(addr(RVA_INV_TXN_REMOVE));

            let mut queued_amount: i64 = 0;
            let mut txn_rem_ok: u32 = 0;
            let n = placements.count as usize;
            for i in 0..n {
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
                ptr::write_unaligned(
                    base.add(REMOVE_OP_KEY) as *mut [u64; 2],
                    [entry.item_key_lo, entry.item_key_hi],
                );
                ptr::write_unaligned(base.add(REMOVE_OP_COUNT) as *mut i64, entry.amount);
                ptr::write_unaligned(base.add(REMOVE_OP_HASH) as *mut u32, CURRENCY_CASH);
                if txn_remove(txn, base, 0) != 0 {
                    txn_rem_ok += 1;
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

            let p_count = placements.count;
            let p_data = placements.data as usize;
            placements.cleanup();

            if op_count > 0 && out_txn_id != none_id {
                Ok(queued_amount)
            } else {
                viper::log!(
                    "bank-balance-editor: remove_currency_from_slot REFUSED inv=0x{:X} txn_obj=0x{:X} unified={} slot=0x{:08X} slot_ptr=0x{:X} amount={} ok={} placements.count={} placements.data=0x{:X} p0=(slot_id=0x{:08X} key={:016X}:{:016X} item={:016X}:{:016X} amt={}) txn_rem_ok={} op_count={} out_txn_id=0x{:08X} none_id=0x{:08X}",
                    inv, txn_obj, unified, slot_hash, slot_ptr, amount, ok, p_count, p_data,
                    p0.slot_id, p0.key_lo, p0.key_hi, p0.item_key_lo, p0.item_key_hi, p0.amount,
                    txn_rem_ok, op_count, out_txn_id, none_id
                );
                Err(Error::Refused("slot refused currency withdrawal"))
            }
        }
    }

    /// Sets `slot_hash` to an exact `target` balance (adding or withdrawing the delta).
    pub fn set_slot_balance(inv: usize, slot_hash: u32, target: i64) -> Result<i64> {
        let clamped = target.clamp(0, super::MAX_BANK_AMOUNT);
        let current = read_slot_balance(inv, slot_hash);
        let delta = clamped - current;
        if delta > 0 {
            let _ = add_currency_to_slot(inv, slot_hash, delta)?;
        } else if delta < 0 {
            let _ = remove_currency_from_slot(inv, slot_hash, -delta)?;
        }
        Ok(clamped)
    }

    /// Sets a protagonist's total bank balance to `target`.
    pub fn set_bank_balance(inv: usize, target: i64) -> Result<i64> {
        let clamped = target.clamp(0, super::MAX_BANK_AMOUNT);
        if is_unified_currency(inv) {
            return set_slot_balance(inv, SLOT_WALLET_CASH, clamped);
        }
        let current = read_bank_balance(inv);
        let delta = clamped - current;
        if delta > 0 {
            let _ = add_currency_to_bank(inv, delta)?;
        } else if delta < 0 {
            let mut to_remove = -delta;
            for &slot in &BANK_SLOTS {
                if to_remove <= 0 {
                    break;
                }
                let bal = read_slot_balance(inv, slot);
                if bal > 0 {
                    let take = bal.min(to_remove);
                    let removed = remove_currency_from_slot(inv, slot, take)?;
                    to_remove = to_remove.saturating_sub(removed);
                }
            }
        }
        Ok(clamped)
    }

    /// Direct `CStatsMgr::SetInt` write bypassing the script-context gate in `STAT_ID_SET_INT`.
    pub fn set_stat_int_direct(g: &Game<'_>, stat: viper::stats::Stat, value: i32) -> Result<()> {
        if !stat.exists(g) {
            return Err(Error::NotFound);
        }
        unsafe {
            let lock_enter: extern "C" fn(usize) = core::mem::transmute(addr(RVA_LOCK_ENTER));
            let lock_leave: extern "C" fn(usize) = core::mem::transmute(addr(RVA_LOCK_LEAVE));
            let parse_stat_id: extern "C" fn(*const [u32; 4], *mut [u32; 3]) =
                core::mem::transmute(addr(RVA_PARSE_STAT_ID));
            let set_int: extern "C" fn(*const [u32; 3], i32, u64) =
                core::mem::transmute(addr(RVA_CSTATSMGR_SET_INT));

            let raw_id: [u32; 4] = [stat.base, stat.item, stat.scope, u32::MAX];
            let mut parsed: [u32; 3] = [0; 3];

            let lock = addr(RVA_SCRIPT_LOCK);
            lock_enter(lock);
            parse_stat_id(&raw_id, &mut parsed);
            set_int(&parsed, value, 1);
            lock_leave(lock);
            Ok(())
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetMode {
    Active,
    Secondary,
    Both,
}

impl TargetMode {
    fn next(self) -> Self {
        match self {
            Self::Active => Self::Secondary,
            Self::Secondary => Self::Both,
            Self::Both => Self::Active,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Active => "Active Protagonist",
            Self::Secondary => "Other Protagonist",
            Self::Both => "Both (Jason & Lucia)",
        }
    }
}

struct State {
    target: TargetMode,
    /// The pocket cash cap the player chose (one of [`POCKET_CAPS`]).
    pocket_cap: i64,
}

impl State {
    fn new() -> Self {
        Self {
            target: TargetMode::Active,
            pocket_cap: engine::GAME_WALLET_CAP,
        }
    }
}

/// Applies `cap` to the game's wallet limit (quietly: the caller reports).
fn apply_pocket_cap(cap: i64) -> Result<()> {
    let before = engine::set_wallet_cap(cap, &POCKET_CAPS)?;
    if before != cap {
        viper::log!("bank-balance-editor: pocket cash cap {before} -> {cap}");
    }
    Ok(())
}

/// The cap after `cur` in [`POCKET_CAPS`] (wrapping back to the game's).
fn next_pocket_cap(cur: i64) -> i64 {
    let i = POCKET_CAPS.iter().position(|&c| c == cur).unwrap_or(0);
    POCKET_CAPS[(i + 1) % POCKET_CAPS.len()]
}

fn pocket_cap_label(cap: i64) -> String {
    if cap == engine::GAME_WALLET_CAP {
        format!("{} (game)", format_dollars(cap))
    } else {
        format_dollars(cap)
    }
}

/// Formats an `i64` dollar amount with comma grouping (e.g. `$1,250,000`).
fn format_dollars(amount: i64) -> String {
    let neg = amount < 0;
    let mut n = amount.unsigned_abs();
    if n == 0 {
        return String::from("$0");
    }
    let mut digits = Vec::new();
    let mut count = 0usize;
    while n > 0 {
        if count > 0 && count % 3 == 0 {
            digits.push(b',');
        }
        digits.push(b'0' + (n % 10) as u8);
        n /= 10;
        count += 1;
    }
    digits.reverse();
    let body = core::str::from_utf8(&digits).unwrap_or("0");
    if neg {
        format!("-${body}")
    } else {
        format!("${body}")
    }
}

/// Parses a user-entered dollar amount like `"5000000"`, `"$5,000,000"`, `"2.5M"`, `"500K"`, `"1B"`.
fn parse_dollar_amount(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    let mut clean = String::new();
    let mut multiplier: i64 = 1;
    for ch in s.chars() {
        match ch {
            '$' | ',' | '_' | ' ' => continue,
            'k' | 'K' => multiplier = 1_000,
            'm' | 'M' => multiplier = 1_000_000,
            'b' | 'B' => multiplier = 1_000_000_000,
            '0'..='9' | '.' => clean.push(ch),
            _ => return None,
        }
    }
    if clean.is_empty() {
        return None;
    }
    if let Some((whole_s, frac_s)) = clean.split_once('.') {
        let whole: i64 = if whole_s.is_empty() {
            0
        } else {
            whole_s.parse().ok()?
        };
        let mut frac_val: i64 = 0;
        let mut frac_div: i64 = 1;
        for ch in frac_s.chars().take(6) {
            let d = ch.to_digit(10)? as i64;
            frac_val = frac_val * 10 + d;
            frac_div *= 10;
        }
        let base = whole.checked_mul(multiplier)?;
        let frac = (frac_val.checked_mul(multiplier)?) / frac_div;
        Some(base.saturating_add(frac).clamp(0, MAX_BANK_AMOUNT))
    } else {
        let v: i64 = clean.parse().ok()?;
        Some(v.saturating_mul(multiplier).clamp(0, MAX_BANK_AMOUNT))
    }
}

/// Resolves target inventories for the selected `TargetMode`.
fn resolve_targets(g: &Game<'_>, mode: TargetMode) -> Result<Vec<engine::ProtagonistInv>> {
    let mut out = Vec::new();
    match mode {
        TargetMode::Active => {
            if let Some(p) = engine::active_inventory() {
                out.push(p);
            }
        }
        TargetMode::Secondary => {
            if let Some(p) = engine::secondary_inventory(g) {
                out.push(p);
            } else {
                let _ = g.notify("Other protagonist not loaded nearby — switch character to edit their bank");
                return Ok(out);
            }
        }
        TargetMode::Both => {
            if let Some(p) = engine::active_inventory() {
                out.push(p);
            }
            if let Some(p) = engine::secondary_inventory(g) {
                out.push(p);
            }
        }
    }
    if out.is_empty() {
        return Err(Error::NoInventory);
    }
    Ok(out)
}

fn add_to_bank(g: &Game<'_>, mode: TargetMode, delta: i64) -> Result<()> {
    let targets = resolve_targets(g, mode)?;
    if targets.is_empty() {
        return Ok(());
    }
    let mut names = Vec::new();
    for t in &targets {
        let cur = engine::read_bank_balance(t.inv);
        let clamped_add = (MAX_BANK_AMOUNT - cur).max(0).min(delta);
        if clamped_add > 0 {
            let added = engine::add_currency_to_bank(t.inv, clamped_add)?;
            let expected = cur.saturating_add(added);
            viper::log!(
                "bank-balance-editor: +{} to {} bank (was {}, target {})",
                format_dollars(added),
                t.label,
                format_dollars(cur),
                format_dollars(expected)
            );
            names.push(format!("{}: {}", t.label, format_dollars(expected)));
        } else {
            names.push(format!("{}: at max", t.label));
        }
    }
    let _ = g.notify(&format!("Bank +{} -> {}", format_dollars(delta), names.join(" | ")));
    Ok(())
}

fn set_exact_bank(g: &Game<'_>, mode: TargetMode, amount: i64) -> Result<()> {
    let targets = resolve_targets(g, mode)?;
    if targets.is_empty() {
        return Ok(());
    }
    let mut names = Vec::new();
    for t in &targets {
        let applied = engine::set_bank_balance(t.inv, amount)?;
        viper::log!(
            "bank-balance-editor: set {} bank to {}",
            t.label,
            format_dollars(applied)
        );
        names.push(t.label);
    }
    let _ = g.notify(&format!(
        "Bank set to {} ({})",
        format_dollars(amount.clamp(0, MAX_BANK_AMOUNT)),
        names.join(" & ")
    ));
    Ok(())
}

fn top_up_wallet(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let cap = engine::wallet_cap().unwrap_or(engine::GAME_WALLET_CAP).clamp(0, viper::items::MAX_CASH_AMOUNT as i64);
    let have = me.cash().unwrap_or(0) as i64;
    if have >= cap {
        let _ = g.notify(&format!("Cash wallet already full ({})", format_dollars(have)));
        return Ok(());
    }
    me.give_cash((cap - have) as u32)?;
    let _ = g.notify(&format!("Wallet topped up to {}", format_dollars(cap)));
    Ok(())
}

fn log_all_currency_slots(g: &Game<'_>) {
    let log_one = |tag: &str, p: &engine::ProtagonistInv| {
        let bank_primary = engine::read_slot_balance(p.inv, engine::SLOT_BANK_PRIMARY);
        let bank_sec = engine::read_slot_balance(p.inv, engine::SLOT_BANK_SECONDARY);
        let bank_alt = engine::read_slot_balance(p.inv, engine::SLOT_BANK_ALT);
        let bank_alt2 = engine::read_slot_balance(p.inv, engine::SLOT_BANK_ALT2);
        let wallet = engine::read_slot_balance(p.inv, engine::SLOT_WALLET_CASH);
        let stash = engine::read_slot_balance(p.inv, engine::SLOT_STASH_CASH);
        let unified = engine::is_unified_currency(p.inv);
        viper::log!(
            "bank-balance-editor: [{tag}: {}] inv=0x{:X} unified={} AccBal(545AA73A)={} AccSec(060676CB)={} AccAlt(3CC9BCDC)={} AccAlt2(54A4FBDB)={} CashBal(96F2DE61)={} StashBal(A1768710)={}",
            p.label,
            p.inv,
            unified,
            bank_primary,
            bank_sec,
            bank_alt,
            bank_alt2,
            wallet,
            stash
        );
    };

    if let Some(act) = engine::active_inventory() {
        log_one("ACTIVE", &act);
    } else {
        viper::log!("bank-balance-editor: [ACTIVE] no inventory");
    }
    if let Some(sec) = engine::secondary_inventory(g) {
        log_one("SECONDARY", &sec);
    } else {
        viper::log!("bank-balance-editor: [SECONDARY] not currently spawned");
    }
    if let Ok(me) = g.player() {
        viper::log!("bank-balance-editor: Ped::cash() = {:?}", me.cash());
    }
}

fn parse_hash_or_name(token: &str) -> u32 {
    let t = token.trim();
    if t.is_empty() || t == "0" {
        return 0;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        if let Ok(v) = u32::from_str_radix(hex, 16) {
            return v;
        }
    }
    viper::hash::joaat(t)
}

/// Parses `"BASE"`, `"BASE/ITEM"`, or `"BASE/ITEM/SCOPE"` into a [`Stat`].
fn parse_stat_spec(spec: &str) -> Stat {
    let mut parts = spec.split('/');
    let base = parts.next().map(parse_hash_or_name).unwrap_or(0);
    let item = parts.next().map(parse_hash_or_name).unwrap_or(0);
    let scope = parts.next().map(parse_hash_or_name).unwrap_or(0);
    Stat::new(base, item, scope)
}

struct BankMenu {
    state: Rc<RefCell<State>>,
}

impl BankMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let st = self.state.borrow();
        let active = engine::active_inventory();
        let secondary = engine::secondary_inventory(g);

        let (active_name, bank_str, wallet_str, stash_str) = match &active {
            Some(p) => (
                p.label,
                format_dollars(engine::read_bank_balance(p.inv)),
                format_dollars(engine::read_slot_balance(p.inv, engine::SLOT_WALLET_CASH)),
                format_dollars(engine::read_slot_balance(p.inv, engine::SLOT_STASH_CASH)),
            ),
            None => (
                "No Player",
                String::from("-"),
                String::from("-"),
                String::from("-"),
            ),
        };

        let target_detail = match st.target {
            TargetMode::Active => format!("{active_name} ({bank_str})"),
            TargetMode::Secondary => match &secondary {
                Some(s) => format!(
                    "{} ({})",
                    s.label,
                    format_dollars(engine::read_bank_balance(s.inv))
                ),
                None => String::from("Not nearby"),
            },
            TargetMode::Both => {
                if let Some(s) = &secondary {
                    format!("{active_name} + {}", s.label)
                } else {
                    format!("{active_name} (other not nearby)")
                }
            }
        };

        let rows = alloc::vec![
            Row::action("Target Account")
                .detail(target_detail)
                .description("Cycle target between Active Protagonist, Other Protagonist (if nearby), or Both"),
            Row::action("+$100,000 to Bank")
                .detail("+100K")
                .description("Deposit $100,000 directly into the target bank account (bypasses $20K wallet cap)"),
            Row::action("+$1,000,000 to Bank")
                .detail("+1M")
                .description("Deposit $1,000,000 directly into the target bank account"),
            Row::action("+$10,000,000 to Bank")
                .detail("+10M")
                .description("Deposit $10,000,000 directly into the target bank account"),
            Row::action("+$100,000,000 to Bank")
                .detail("+100M")
                .description("Deposit $100,000,000 directly into the target bank account"),
            Row::action("Set Exact Bank Balance...")
                .detail(bank_str.clone())
                .description("Enter any exact dollar amount (supports 5000000, 5M, 250K, 1B)"),
            Row::action("Reset Bank Balance to $0")
                .detail("$0")
                .description("Withdraws all funds from the target bank account"),
            Row::action("Top Up Cash Wallet")
                .detail(wallet_str)
                .description("Fills the active protagonist's cash wallet up to the current pocket cash cap"),
            Row::action("Raise Pocket Cash Cap")
                .detail(pocket_cap_label(st.pocket_cap))
                .description("Cycle the most cash you can carry: $20,000 (game) / $100K / $1M / $10M / $100M. Saved; applies to Jason and Lucia"),
            Row::action("+$100,000 to Stash")
                .detail(stash_str.clone())
                .description("Adds $100,000 to the target safehouse cash stash (StashBal)"),
            Row::action("Set Exact Stash Balance...")
                .detail(stash_str)
                .description("Set the safehouse cash stash to any exact amount"),
            Row::submenu("Diagnostics & Stat Probe")
                .description("Log all currency slots or probe/write CStatsMgr stats"),
        ];

        Page::new(PAGE_MAIN, format!("Bank Editor ({active_name}: {bank_str})"), rows)
    }

    fn build_diag(&self) -> Page {
        let rows = alloc::vec![
            Row::action("Log All Currency Slots")
                .description("Writes AccBal, CashBal, and StashBal slot totals to viper.log"),
            Row::action("Probe Stat (base/item/scope)...")
                .description("Checks STAT_IS_VALID and logs int/float/bool values to viper.log"),
            Row::action("Set Int Stat (CStatsMgr)...")
                .description("Format: BASE[/ITEM[/SCOPE]]=VALUE (writes directly via CStatsMgr_SetInt)"),
        ];
        Page::new(PAGE_DIAG, "Bank Diagnostics & Stat Probe", rows)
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

impl MenuHandler for BankMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_TARGET,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.target = st.target.next();
                    let _ = g.notify(&format!("Target: {}", st.target.label()));
                }
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_ADD_100K,
            } => {
                let mode = self.state.borrow().target;
                add_to_bank(g, mode, 100_000)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_ADD_1M,
            } => {
                let mode = self.state.borrow().target;
                add_to_bank(g, mode, 1_000_000)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_ADD_10M,
            } => {
                let mode = self.state.borrow().target;
                add_to_bank(g, mode, 10_000_000)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_ADD_100M,
            } => {
                let mode = self.state.borrow().target;
                add_to_bank(g, mode, 100_000_000)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SET_EXACT,
            } => {
                let mode = self.state.borrow().target;
                let current = engine::active_inventory()
                    .map(|p| engine::read_bank_balance(p.inv))
                    .unwrap_or(0);
                let suggested = format!("{current}");
                return g.ask_text(
                    "Set exact bank balance (e.g. 5000000, 25M, 1B)",
                    &suggested,
                    move |g, answer| {
                        let Some(text) = answer else {
                            return Ok(());
                        };
                        let Some(amount) = parse_dollar_amount(&text) else {
                            let _ = g.notify("Invalid amount (use digits or K/M/B suffix)");
                            return Ok(());
                        };
                        set_exact_bank(g, mode, amount)
                    },
                );
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_ZERO_BANK,
            } => {
                let mode = self.state.borrow().target;
                set_exact_bank(g, mode, 0)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_WALLET_TOPUP,
            } => {
                top_up_wallet(g)?;
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_POCKET_CAP,
            } => {
                let cap = next_pocket_cap(self.state.borrow().pocket_cap);
                match apply_pocket_cap(cap) {
                    Ok(()) => {
                        self.state.borrow_mut().pocket_cap = cap;
                        let settings = g.settings();
                        let _ = settings.set(SETTING_POCKET_CAP, cap);
                        let _ = settings.save();
                        let _ = g.notify(&format!("Pocket cash cap: {}", pocket_cap_label(cap)));
                    }
                    Err(e) => {
                        let _ = g.notify("Couldn't change the pocket cash cap (see viper.log)");
                        return Err(e);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STASH_ADD_100K,
            } => {
                let mode = self.state.borrow().target;
                let targets = resolve_targets(g, mode)?;
                for t in &targets {
                    let _ = engine::add_currency_to_slot(t.inv, engine::SLOT_STASH_CASH, 100_000)?;
                }
                if !targets.is_empty() {
                    let _ = g.notify("Stash +$100,000");
                }
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STASH_SET_EXACT,
            } => {
                let mode = self.state.borrow().target;
                let current = engine::active_inventory()
                    .map(|p| engine::read_slot_balance(p.inv, engine::SLOT_STASH_CASH))
                    .unwrap_or(0);
                let suggested = format!("{current}");
                return g.ask_text(
                    "Set exact stash balance (e.g. 500000, 5M)",
                    &suggested,
                    move |g, answer| {
                        let Some(text) = answer else {
                            return Ok(());
                        };
                        let Some(amount) = parse_dollar_amount(&text) else {
                            let _ = g.notify("Invalid amount");
                            return Ok(());
                        };
                        let targets = resolve_targets(g, mode)?;
                        for t in &targets {
                            let _ = engine::set_slot_balance(t.inv, engine::SLOT_STASH_CASH, amount)?;
                        }
                        if !targets.is_empty() {
                            let _ = g.notify(&format!("Stash set to {}", format_dollars(amount)));
                        }
                        Ok(())
                    },
                );
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_DIAG_SUBMENU,
            } => {
                menu.push(self.build_diag());
            }
            Event::Selected {
                page: PAGE_DIAG,
                row: DIAG_LOG_SLOTS,
            } => {
                log_all_currency_slots(g);
                let _ = g.notify("Logged all currency slot balances to viper.log");
            }
            Event::Selected {
                page: PAGE_DIAG,
                row: DIAG_PROBE_STAT,
            } => {
                return g.ask_text(
                    "Stat to probe (BASE[/ITEM[/SCOPE]], name or 0xHEX)",
                    "0xD3526971/0xAE6E9C22/0x5B5EEFFE",
                    |g, answer| {
                        let Some(text) = answer else {
                            return Ok(());
                        };
                        let stat = parse_stat_spec(&text);
                        let valid = stat.exists(g);
                        let iv = stat.int(g);
                        let fv = stat.float(g);
                        let bv = stat.bool(g);
                        viper::log!(
                            "bank-balance-editor: probe({text}) -> (0x{:08X}, 0x{:08X}, 0x{:08X}) valid={valid} int={iv:?} float={fv:?} bool={bv:?}",
                            stat.base,
                            stat.item,
                            stat.scope
                        );
                        let _ = g.notify(&format!(
                            "valid={valid} int={iv:?} float={fv:?} (logged)"
                        ));
                        Ok(())
                    },
                );
            }
            Event::Selected {
                page: PAGE_DIAG,
                row: DIAG_SET_STAT_INT,
            } => {
                return g.ask_text(
                    "Set int stat: BASE[/ITEM[/SCOPE]]=VALUE",
                    "",
                    |g, answer| {
                        let Some(text) = answer else {
                            return Ok(());
                        };
                        let Some((spec, val_str)) = text.split_once('=') else {
                            let _ = g.notify("Use format BASE[/ITEM[/SCOPE]]=VALUE");
                            return Ok(());
                        };
                        let stat = parse_stat_spec(spec);
                        let Ok(val) = val_str.trim().parse::<i32>() else {
                            let _ = g.notify("Invalid i32 value");
                            return Ok(());
                        };
                        engine::set_stat_int_direct(g, stat, val)?;
                        let readback = stat.int(g);
                        viper::log!(
                            "bank-balance-editor: set_stat_int_direct(0x{:08X}, 0x{:08X}, 0x{:08X}) = {val} -> readback={readback:?}",
                            stat.base,
                            stat.item,
                            stat.scope
                        );
                        let _ = g.notify(&format!("Stat set -> readback={readback:?}"));
                        Ok(())
                    },
                );
            }
            _ => {}
        }
        Ok(())
    }
}

fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(State::new()));

    // Pocket cash cap: restore the saved choice and keep it applied (the item data can be
    // reloaded, e.g. on a save load).
    {
        let state = state.clone();
        m.on_start(move |g| {
            let saved = g.settings().get_i64(SETTING_POCKET_CAP).unwrap_or(engine::GAME_WALLET_CAP);
            let cap = if POCKET_CAPS.contains(&saved) { saved } else { engine::GAME_WALLET_CAP };
            state.borrow_mut().pocket_cap = cap;
            if cap != engine::GAME_WALLET_CAP {
                if let Err(e) = apply_pocket_cap(cap) {
                    viper::log!("bank-balance-editor: pocket cash cap not applied: {e:?}");
                }
            }
            let state = state.clone();
            g.every(POCKET_CAP_REAPPLY_MS, move |_| {
                // Only ever raise: a higher known cap was set by another mod (the F4 trainer offers
                // the same caps), so with both loaded the higher choice wins instead of the two
                // rewriting each other every few seconds.
                let cap = state.borrow().pocket_cap;
                if cap != engine::GAME_WALLET_CAP && engine::wallet_cap().is_some_and(|c| c < cap) {
                    let _ = apply_pocket_cap(cap);
                }
                Ok(Flow::Continue)
            });
            Ok(())
        });
    }
    {
        let state = state.clone();
        m.on_unload(move |_| {
            // Put the game's cap back only while the wallet still holds this mod's own.
            let cap = state.borrow().pocket_cap;
            if cap != engine::GAME_WALLET_CAP && engine::wallet_cap() == Some(cap) {
                let _ = apply_pocket_cap(engine::GAME_WALLET_CAP);
            }
            Ok(())
        });
    }

    m.action("bank_add_1m", Key::None, |g| {
        add_to_bank(g, TargetMode::Active, 1_000_000)
    });

    m.action("bank_add_10m", Key::None, |g| {
        add_to_bank(g, TargetMode::Active, 10_000_000)
    });

    m.action("wallet_top_up", Key::None, |g| top_up_wallet(g));

    m.menu(Key::F10, BankMenu { state });
}
