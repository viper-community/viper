//! Character extras:
//! - 2,530 Ped catalog (model changer with Save Protection + companion spawner)
//! - 6,311 Wardrobe catalog + SplitMix64 Randomizer + per-slot Wardrobe Locks
//! - 742 verified Scenarios + Stop Scenario
//! - 48+ Animation Player + Custom Dict/Clip via `ask_text` + playback flags
//! - Training & Fitness (Stamina, Strength, Lung Capacity, Driving, Flying, Shooting, Stealth, Mental State)
//! - Wallet / Bank / Stash cash editor & transfers

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr;

use viper::appearance::{Item, Outfit};
use viper::commands::Args;
use viper::menu::{Menu, Page, Row, RowValue};
use viper::{Error, Game, Model, Result};

use crate::data::ci_contains;
use crate::data::peds::{PED_CATALOG, PED_CATS};
use crate::data::scenarios::{ANIM_CATS, ANIM_PRESETS, SCENARIOS, SCENARIO_CATS};
use crate::data::wardrobe::{WARDROBE_CATS, WARDROBE_ITEMS};
use crate::story_flow::StoryFlowState;

pub const PAGE_PED_CATS: u32 = 360;
pub const PAGE_PED_LIST: u32 = 361;
pub const PAGE_WARDROBE_MAIN: u32 = 362;
pub const PAGE_WARDROBE_LOCKS: u32 = 363;
pub const PAGE_WARDROBE_CATS: u32 = 364;
pub const PAGE_WARDROBE_LIST: u32 = 365;
pub const PAGE_SCENARIO_CATS: u32 = 366;
pub const PAGE_SCENARIO_LIST: u32 = 367;
pub const PAGE_ANIM_MAIN: u32 = 368;
pub const PAGE_ANIM_LIST: u32 = 369;
pub const PAGE_TRAINING_FITNESS: u32 = 370;
pub const PAGE_BANK_STASH: u32 = 371;

const MAX_DISPLAY_ROWS: usize = 160;
const DEFAULT_WARDROBE_VARIANT: u32 = 0x44E2_1C90;

// Verified GTA VI 1.0.2.1 Scenario & Animation native hashes.
const HASH_TASK_START_SCENARIO_IN_PLACE_HASH: u64 = 0xEDD6_EAB0_ADB4_ABC9;
const HASH_CLEAR_PED_TASKS_IMMEDIATELY: u64 = 0x834C_DF67_555C_B075;
const HASH_REQUEST_ANIM_DICT: u64 = 0xCDE0_6B4B_579D_5D52;
const HASH_HAS_ANIM_DICT_LOADED: u64 = 0xFF64_BF35_D800_9017;
const HASH_REMOVE_ANIM_DICT: u64 = 0xAC5C_C2B9_B89C_EBAF;
const HASH_DOES_ANIM_DICT_EXIST: u64 = 0xF280_EAF2_AC80_BB34;
const HASH_PLAY_ENTITY_SCRIPTED_ANIM: u64 = 0xB818_030E_885E_113A;
const HASH_STOP_ANIM_TASK: u64 = 0x2BF1_5FF5_6800_C95E;
const HASH_STOP_ANIM_PLAYBACK: u64 = 0x2DC7_3A2E_11F7_366D;

// Verified GTA VI 1.0.2.1 attribute & stat hashes.
const HASH_SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B8_2B1A_A25E_D1FD;
const HASH_GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const HASH_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB6_83FC_651C_CE47;
const HASH_GET_CHAR_STAT_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const HASH_SET_CHAR_ATTRIBUTE_POINTS: u64 = 0xC944_1974_E6FA_0BD7;
const HASH_RESTORE_PED_STAMINA: u64 = 0x7640_5DE0_98A9_7F2F;

/// Binary-verified 0x90-byte 16-byte-aligned ScriptedAnimParams for PLAY_ENTITY_SCRIPTED_ANIM.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
struct ScriptedAnimParams {
    header: u64,
    anim_dict_hash: u32,
    anim_clip_hash: u32,
    start_phase: f32,
    playback_rate: f32,
    weight: f32,
    filter_hash: u32,
    blend_in_duration: f32,
    blend_out_duration: f32,
    duration_ms: i32,
    pad_2c: [u8; 12],
    anim_flags: u64,
    secondary_flags: u64,
    ik_control_flags: u64,
    blend_in_override: f32,
    pad_54: u32,
    initial_pos: [f32; 3],
    pad_64: u32,
    initial_rot: [f32; 3],
    pad_74: u32,
    facial_clip_hash: u32,
    pad_7c: [u32; 3],
    b_flag: u8,
    pad_89: [u8; 7],
}

const _: () = assert!(core::mem::size_of::<ScriptedAnimParams>() == 0x90);

impl ScriptedAnimParams {
    fn new(dict: u32, clip: u32, rate: f32, flags: u64, upper_secondary: bool) -> Self {
        Self {
            header: 0,
            anim_dict_hash: dict,
            anim_clip_hash: clip,
            start_phase: 0.0,
            playback_rate: rate.clamp(0.25, 2.5),
            weight: 1.0,
            filter_hash: 0,
            blend_in_duration: 0.25,
            blend_out_duration: 0.25,
            duration_ms: -1,
            pad_2c: [0; 12],
            anim_flags: flags,
            secondary_flags: if upper_secondary { 1 } else { 0 },
            ik_control_flags: 0,
            blend_in_override: -1.0,
            pad_54: 0,
            initial_pos: [0.0; 3],
            pad_64: 0,
            initial_rot: [0.0; 3],
            pad_74: 0,
            facial_clip_hash: 0,
            pad_7c: [0; 3],
            b_flag: 0,
            pad_89: [0; 7],
        }
    }
}

/// 5 Per-slot Wardrobe Locks (Head, Torso, Legs, Shoes, Accessories).
#[derive(Clone, Copy, Default)]
pub struct WardrobeLocks {
    pub head: bool,
    pub torso: bool,
    pub legs: bool,
    pub shoes: bool,
    pub accessories: bool,
}

/// 8 Training & Fitness skill levels (0..=100).
#[derive(Clone, Copy)]
pub struct FitnessLevels {
    pub values: [i32; 8],
}

impl Default for FitnessLevels {
    fn default() -> Self {
        Self { values: [50; 8] }
    }
}

struct SkillDef {
    id: &'static str,
    label: &'static str,
    attr_ids: &'static [i32],
    desc: &'static str,
}

const FITNESS_SKILLS: [SkillDef; 8] = [
    SkillDef { id: "fit_stamina", label: "Stamina", attr_ids: &[1, 31], desc: "Cardio / Stamina core rank and max stamina bar (0-100)." },
    SkillDef { id: "fit_strength", label: "Strength", attr_ids: &[19, 29, 0, 30], desc: "Physical strength, muscle physique, and max health (0-100)." },
    SkillDef { id: "fit_lung", label: "Lung Capacity", attr_ids: &[20, 25], desc: "Underwater breath / lung capacity and stamina regen (0-100)." },
    SkillDef { id: "fit_driving", label: "Driving", attr_ids: &[32], desc: "Vehicle handling, recovery, and driving control skill (0-100)." },
    SkillDef { id: "fit_flying", label: "Flying", attr_ids: &[33], desc: "Aircraft turbulence dampening and flying control skill (0-100)." },
    SkillDef { id: "fit_shooting", label: "Shooting", attr_ids: &[35, 3], desc: "Weapon recoil, reload speed, and shooting proficiency (0-100)." },
    SkillDef { id: "fit_stealth", label: "Stealth", attr_ids: &[2, 26], desc: "Movement noise suppression and stealth proficiency (0-100)." },
    SkillDef { id: "fit_mental", label: "Mental State", attr_ids: &[27], desc: "Focus composure and mental state intensity (0-100)." },
];

pub struct CharExtras {
    // Ped catalog state
    ped_companion_mode: bool,
    ped_cat_filter: Option<u8>,
    listed_peds: Vec<usize>,
    // Wardrobe state
    wardrobe_group: u8, // 0 = Clothing, 1 = Hair & Body
    wardrobe_cat_filter: Option<u8>,
    listed_wardrobe: Vec<usize>,
    locks: WardrobeLocks,
    rng_state: u64,
    // Scenario state
    scenario_cat_filter: Option<u8>,
    listed_scenarios: Vec<usize>,
    // Anim player state
    anim_cat_filter: Option<u8>,
    listed_anims: Vec<usize>,
    anim_loop: bool,
    anim_upper_body: bool,
    anim_freeze: bool,
    anim_speed: f32,
    last_anim_dict: u32,
    last_anim_clip: u32,
    // Fitness state
    fitness: FitnessLevels,
}

impl Default for CharExtras {
    fn default() -> Self {
        Self {
            ped_companion_mode: false,
            ped_cat_filter: None,
            listed_peds: Vec::new(),
            wardrobe_group: 0,
            wardrobe_cat_filter: None,
            listed_wardrobe: Vec::new(),
            locks: WardrobeLocks::default(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
            scenario_cat_filter: None,
            listed_scenarios: Vec::new(),
            anim_cat_filter: None,
            listed_anims: Vec::new(),
            anim_loop: true,
            anim_upper_body: false,
            anim_freeze: false,
            anim_speed: 1.0,
            last_anim_dict: 0,
            last_anim_clip: 0,
            fitness: FitnessLevels::default(),
        }
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn equip_wardrobe_hashes(g: &Game<'_>, hashes: &[u32], notice: String) -> Result<()> {
    let me = g.player()?;
    let outfit = Outfit::of(g, &me).or_else(|_| Outfit::new(g))?;
    let mut added = 0usize;
    for &h in hashes {
        if outfit
            .add(g, Item { hash: h, variant: DEFAULT_WARDROBE_VARIANT })
            .is_ok()
            || outfit.add(g, Item { hash: h, variant: 0 }).is_ok()
        {
            added += 1;
        }
    }
    if added == 0 {
        outfit.release(g);
        let _ = g.notify("Item not compatible with current character model");
        return Ok(());
    }
    outfit.apply(g, &me, move |g, res| {
        outfit.release(g);
        match res {
            Ok(()) => {
                let _ = g.notify(&notice);
            }
            Err(_) => {
                let _ = g.notify("Could not apply wardrobe item(s)");
            }
        }
        Ok(())
    })
}

fn play_scenario_hash(g: &Game<'_>, hash: u32, label: &str) -> Result<()> {
    let me = g.player()?;
    let ped = me.entity().handle()?;
    let hdg = me.heading().unwrap_or(0.0);
    unsafe {
        let mut clr = Args::new();
        clr.handle(ped).bool(false).bool(false);
        let _ = g.call_by_hash(HASH_CLEAR_PED_TASKS_IMMEDIATELY, &clr, 0);

        let mut a = Args::new();
        a.handle(ped)
            .u32(hash)
            .i32(-1)
            .bool(true)
            .u32(0)
            .f32(hdg)
            .bool(false);
        let _ = g.call_by_hash(HASH_TASK_START_SCENARIO_IN_PLACE_HASH, &a, 0);
    }
    let _ = g.notify(&format!("Scenario: {label}"));
    Ok(())
}

fn stop_scenario_or_anim(g: &Game<'_>, dict: &mut u32, clip: &mut u32) -> Result<()> {
    let me = g.player()?;
    let ped = me.entity().handle()?;
    unsafe {
        if *dict != 0 && *clip != 0 {
            let mut a = Args::new();
            a.handle(ped).u32(*dict).u32(*clip).f32(-4.0);
            let _ = g.call_by_hash(HASH_STOP_ANIM_TASK, &a, 0);
            let mut r = Args::new();
            r.u32(*dict);
            let _ = g.call_by_hash(HASH_REMOVE_ANIM_DICT, &r, 0);
        }
        for sec in [false, true] {
            let mut sp = Args::new();
            sp.handle(ped).u64(0).bool(sec);
            let _ = g.call_by_hash(HASH_STOP_ANIM_PLAYBACK, &sp, 0);
        }
        let mut clr = Args::new();
        clr.handle(ped).bool(false).bool(false);
        let _ = g.call_by_hash(HASH_CLEAR_PED_TASKS_IMMEDIATELY, &clr, 0);
    }
    *dict = 0;
    *clip = 0;
    Ok(())
}

fn play_custom_anim_dict_clip(
    g: &Game<'_>,
    dict_hash: u32,
    clip_hash: u32,
    label: String,
    loop_anim: bool,
    upper_body: bool,
    hold_last: bool,
    speed: f32,
) -> Result<()> {
    let exists = unsafe {
        let mut a = Args::new();
        a.u32(dict_hash);
        g.call_by_hash(HASH_DOES_ANIM_DICT_EXIST, &a, 1)
            .map(|r| r.bool())
            .unwrap_or(true)
    };
    if !exists {
        let _ = g.notify(&format!("Anim dict 0x{dict_hash:08X} does not exist"));
        return Ok(());
    }
    unsafe {
        let mut req = Args::new();
        req.u32(dict_hash);
        let _ = g.call_by_hash(HASH_REQUEST_ANIM_DICT, &req, 0);
    }
    let mut flags: u64 = 0;
    if loop_anim {
        flags |= 1 << 0;
    }
    if hold_last {
        flags |= 1 << 1;
    }
    if upper_body {
        flags |= (1 << 4) | (1 << 5);
    }
    let _ = g.notify(&format!("Streaming animation {label}..."));
    g.sequence("viper/play_custom_anim")
        .require(5_000, move |g| unsafe {
            let mut a = Args::new();
            a.u32(dict_hash);
            g.call_by_hash(HASH_HAS_ANIM_DICT_LOADED, &a, 1)
                .is_some_and(|r| r.bool())
        })
        .then(move |g| {
            let me = g.player()?;
            let ped = me.entity().handle()?;
            let params = ScriptedAnimParams::new(dict_hash, clip_hash, speed, flags, upper_body);
            unsafe {
                let mut a = Args::new();
                a.handle(ped).ptr(&params as *const ScriptedAnimParams);
                let _ = g.call_by_hash(HASH_PLAY_ENTITY_SCRIPTED_ANIM, &a, 0);
            }
            let _ = g.notify(&format!("Playing animation: {label}"));
            Ok(())
        })
        .start();
    Ok(())
}

fn apply_skill_level(g: &Game<'_>, skill_idx: usize, level: i32) -> Result<()> {
    let def = &FITNESS_SKILLS[skill_idx];
    let me = g.player()?;
    let ped = me.entity().handle()?;
    let val = level.clamp(0, 100);
    unsafe {
        let cid = (|| -> Option<i32> {
            let pi = g.call_by_hash(HASH_GET_PLAYER_INDEX, &Args::new(), 1)?.i32();
            let mut a = Args::new();
            a.i32(pi);
            let ch = g.call_by_hash(HASH_VI_GET_PLAYER_CHARACTER_HASH, &a, 1)?.i32();
            let mut b = Args::new();
            b.i32(ch);
            Some(g.call_by_hash(HASH_GET_CHAR_STAT_ID, &b, 1)?.i32())
        })();
        for &attr in def.attr_ids {
            if let Some(c) = cid {
                let mut a = Args::new();
                a.i32(c).i32(attr).i32(val);
                let _ = g.call_by_hash(HASH_SET_CHAR_ATTRIBUTE_POINTS, &a, 0);
            }
            let mut a2 = Args::new();
            a2.handle(ped).i32(attr).i32(val);
            let _ = g.call_by_hash(HASH_SET_ATTRIBUTE_BASE_RANK, &a2, 0);
        }
        if skill_idx == 0 {
            let mut s = Args::new();
            s.handle(ped).f32(100.0);
            let _ = g.call_by_hash(HASH_RESTORE_PED_STAMINA, &s, 0);
        }
    }
    if skill_idx == 5 {
        let _ = me.set_accuracy(val.clamp(10, 100) as u32);
    }
    Ok(())
}

/// Low-level GTA VI 1.0.2.1 Wallet / Bank / Stash inventory currency operations.
mod accounts {
    use super::*;

    const CURRENCY_CASH: u32 = 0x7C40_7083;
    pub const SLOT_WALLET: u32 = 0x96F2_DE61;
    pub const SLOT_BANK_PRIMARY: u32 = 0x545A_A73A;
    pub const SLOT_BANK_ALT: u32 = 0x3CC9_BCDC;
    pub const SLOT_STASH: u32 = 0xA176_8710;

    const RVA_LOCAL_PLAYER_PED: usize = 0x0AB5_6E38;
    const RVA_INVENTORY_GET: usize = 0x050A_B0D0;
    const RVA_INV_SLOT_ITEM_COUNT: usize = 0x00B1_EF00;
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

    const ENTITY_ID_OFFSET: usize = 0x9C;
    const INV_TXN_OBJECT_OFFSET: usize = 0x198;
    const TXN_OP_COUNT_OFFSET: usize = 0x16C;
    const ITEM_ADD_REASON: u32 = 0xBC94_03C8;
    const ITEM_REMOVE_REASON: u32 = 0x3B8F_078A;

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
            Self { capacity: 4, count: 0, data: ptr::null_mut(), inline_buf: [Placement::ZERO; 4] }
        }
        fn init_inline(&mut self) {
            self.capacity = 4;
            self.count = 0;
            self.data = self.inline_buf.as_mut_ptr();
        }
        unsafe fn cleanup(&mut self) {
            let inline_ptr = self.inline_buf.as_mut_ptr();
            if !self.data.is_null() && self.data != inline_ptr {
                let free_fn: extern "C" fn(*mut Placement) = core::mem::transmute(addr(RVA_GAME_FREE));
                free_fn(self.data);
            }
            self.data = inline_ptr;
            self.count = 0;
            self.capacity = 4;
        }
    }

    #[repr(C, align(16))]
    struct AddOpBuf([u8; 0x240]);
    #[repr(C, align(16))]
    struct RemoveOpBuf([u8; 0x40]);
    #[repr(C, align(16))]
    struct Guid16([u8; 16]);

    pub fn active_inv() -> Option<usize> {
        unsafe {
            let ped = ptr::read_unaligned(addr(RVA_LOCAL_PLAYER_PED) as *const usize);
            if !plausible(ped) {
                return None;
            }
            let eid = ptr::read_unaligned((ped + ENTITY_ID_OFFSET) as *const u32);
            if eid == 0 {
                return None;
            }
            let get_inv: extern "C" fn(u32) -> usize = core::mem::transmute(addr(RVA_INVENTORY_GET));
            let inv = get_inv(eid);
            plausible(inv).then_some(inv)
        }
    }

    pub fn read_slot(inv: usize, slot: u32) -> i64 {
        if !plausible(inv) {
            return 0;
        }
        unsafe {
            let f: extern "C" fn(usize, u32, u32) -> i64 =
                core::mem::transmute(addr(RVA_INV_SLOT_ITEM_COUNT));
            f(inv, CURRENCY_CASH, slot).max(0)
        }
    }

    pub fn read_balances() -> (i64, i64, i64) {
        let Some(inv) = active_inv() else {
            return (0, 0, 0);
        };
        let wallet = read_slot(inv, SLOT_WALLET);
        let bank_p = read_slot(inv, SLOT_BANK_PRIMARY);
        let bank = if bank_p > 0 { bank_p } else { read_slot(inv, SLOT_BANK_ALT) };
        let stash = read_slot(inv, SLOT_STASH);
        (wallet, bank, stash)
    }

    pub fn add_to_slot(slot_hash: u32, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        let inv = active_inv().ok_or(Error::NoInventory)?;
        unsafe {
            let q = ptr::read_unaligned((inv + INV_TXN_OBJECT_OFFSET) as *const usize);
            let txn_obj = if plausible(q) { q } else { inv };
            let find_slot: extern "C" fn(u32) -> usize =
                core::mem::transmute(addr(RVA_SLOT_REGISTRY_FIND));
            let slot_ptr = find_slot(slot_hash);
            if !plausible(slot_ptr) {
                return Err(Error::NotFound);
            }
            let begin_txn: extern "C" fn(usize, u32, u8) -> usize =
                core::mem::transmute(addr(RVA_INV_BEGIN_TXN));
            let mut txn = begin_txn(txn_obj, ITEM_ADD_REASON, 0);
            if !plausible(txn) {
                return Err(Error::Refused("begin_txn failed"));
            }
            let mut placements = PlacementVec::new();
            placements.init_inline();
            let find_add: extern "C" fn(usize, u32, i64, *mut PlacementVec, usize, usize) -> u8 =
                core::mem::transmute(addr(RVA_INV_FIND_PLACEMENTS_ADD));
            let ok = find_add(txn_obj, CURRENCY_CASH, amount, &mut placements, slot_ptr, 0);
            let mut queued = 0i64;
            if ok != 0 && placements.count > 0 && !placements.data.is_null() {
                let ctor: extern "C" fn(*mut u8, u32, i64, *const Placement, u32, u8, u32, *const Guid16, u64, u8) =
                    core::mem::transmute(addr(RVA_INV_ADD_OP_CTOR));
                let txn_add: extern "C" fn(usize, *mut u8, u8) -> u8 =
                    core::mem::transmute(addr(RVA_INV_TXN_ADD));
                let dtor: extern "C" fn(*mut u8) = core::mem::transmute(addr(RVA_INV_ADD_OP_DTOR));
                let zero_guid = Guid16(ptr::read_unaligned(addr(RVA_ZERO_GUID) as *const [u8; 16]));
                for i in 0..placements.count as usize {
                    let p = placements.data.add(i);
                    let e = *p;
                    if e.slot_id == 0 || e.key_lo == 0 || e.key_hi == 0 || e.amount <= 0 {
                        continue;
                    }
                    let mut op = AddOpBuf([0u8; 0x240]);
                    ctor(op.0.as_mut_ptr(), CURRENCY_CASH, e.amount, p, e.slot_id, 0, ITEM_ADD_REASON, &zero_guid, 0, 1);
                    if txn_add(txn, op.0.as_mut_ptr(), 0) != 0 {
                        queued = queued.saturating_add(e.amount);
                    }
                    dtor(op.0.as_mut_ptr());
                }
            }
            let op_count = ptr::read_unaligned((txn + TXN_OP_COUNT_OFFSET) as *const u32);
            let none_id = ptr::read_unaligned(addr(RVA_INV_TXN_NONE) as *const u32);
            let mut out_id = none_id;
            if op_count > 0 {
                let submit: extern "C" fn(usize, *mut u32, *mut usize) =
                    core::mem::transmute(addr(RVA_INV_SUBMIT_TXN));
                submit(txn_obj, &mut out_id, &mut txn);
            } else {
                let vtbl = ptr::read_unaligned(txn as *const usize);
                if plausible(vtbl) {
                    let dtor: extern "C" fn(usize, u32) =
                        core::mem::transmute(ptr::read_unaligned((vtbl + 0x18) as *const usize));
                    dtor(txn, 1);
                }
            }
            placements.cleanup();
            if op_count > 0 && out_id != none_id {
                Ok(queued)
            } else {
                Err(Error::Refused("slot refused deposit"))
            }
        }
    }

    pub fn remove_from_slot(slot_hash: u32, amount: i64) -> Result<i64> {
        if amount <= 0 {
            return Err(Error::InvalidArgument("amount must be > 0"));
        }
        let inv = active_inv().ok_or(Error::NoInventory)?;
        unsafe {
            let q = ptr::read_unaligned((inv + INV_TXN_OBJECT_OFFSET) as *const usize);
            let txn_obj = if plausible(q) { q } else { inv };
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
                return Err(Error::Refused("slot has insufficient cash"));
            }
            let begin_txn: extern "C" fn(usize, u32, u8) -> usize =
                core::mem::transmute(addr(RVA_INV_BEGIN_TXN));
            let mut txn = begin_txn(txn_obj, ITEM_REMOVE_REASON, 0);
            if !plausible(txn) {
                placements.cleanup();
                return Err(Error::Refused("begin_txn failed"));
            }
            let txn_rem: extern "C" fn(usize, *mut u8, u8) -> u8 =
                core::mem::transmute(addr(RVA_INV_TXN_REMOVE));
            let mut queued = 0i64;
            for i in 0..placements.count as usize {
                let e = *placements.data.add(i);
                if e.slot_id == 0 || e.key_lo == 0 || e.key_hi == 0 || e.item_key_lo == 0 || e.item_key_hi == 0 || e.amount <= 0 {
                    continue;
                }
                let mut op = RemoveOpBuf([0u8; 0x40]);
                let base = op.0.as_mut_ptr();
                ptr::write_unaligned(base.add(0x10) as *mut u32, ITEM_REMOVE_REASON);
                ptr::write_unaligned(base.add(0x18) as *mut [u64; 2], [e.item_key_lo, e.item_key_hi]);
                ptr::write_unaligned(base.add(0x28) as *mut i64, e.amount);
                ptr::write_unaligned(base.add(0x30) as *mut u32, CURRENCY_CASH);
                if txn_rem(txn, base, 0) != 0 {
                    queued = queued.saturating_add(e.amount);
                }
            }
            let op_count = ptr::read_unaligned((txn + TXN_OP_COUNT_OFFSET) as *const u32);
            let none_id = ptr::read_unaligned(addr(RVA_INV_TXN_NONE) as *const u32);
            let mut out_id = none_id;
            if op_count > 0 {
                let submit: extern "C" fn(usize, *mut u32, *mut usize) =
                    core::mem::transmute(addr(RVA_INV_SUBMIT_TXN));
                submit(txn_obj, &mut out_id, &mut txn);
            } else {
                let vtbl = ptr::read_unaligned(txn as *const usize);
                if plausible(vtbl) {
                    let dtor: extern "C" fn(usize, u32) =
                        core::mem::transmute(ptr::read_unaligned((vtbl + 0x18) as *const usize));
                    dtor(txn, 1);
                }
            }
            placements.cleanup();
            if op_count > 0 && out_id != none_id {
                Ok(queued)
            } else {
                Err(Error::Refused("slot refused withdrawal"))
            }
        }
    }
}

impl CharExtras {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_PED_CATS..=PAGE_BANK_STASH).contains(&page)
    }

    pub fn ped_cats_page(&self) -> Page {
        let mut rows = alloc::vec![
            Row::toggle("Spawn as Companion (OFF = Switch Model)", self.ped_companion_mode)
                .id("ped_mode")
                .no_remember()
                .description("OFF: safely switches player model (Save Protection guarded). ON: spawns selected ped as a companion."),
            Row::action("Enter Custom Ped Name / 0xHash")
                .id("ped_custom")
                .description("Type any ped model name (MM3-64) or 64-bit 0xHash."),
            Row::submenu("Search All 2,530 Peds")
                .id("ped_all")
                .detail(format!("{}", PED_CATALOG.len()))
                .description("Crash-free searchable catalog of 2,530 named GTA VI peds & wildlife."),
        ];
        for &(label, _, count) in PED_CATS.iter() {
            rows.push(
                Row::submenu(label)
                    .detail(format!("{count}"))
                    .description(format!("Browse {count} {label} models.")),
            );
        }
        Page::new(PAGE_PED_CATS, "Ped Catalog (2,530)", rows).key("ped_catalog")
    }

    fn build_ped_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_peds.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, p) in PED_CATALOG.iter().enumerate() {
            if let Some(c) = self.ped_cat_filter {
                if p.cat != c {
                    continue;
                }
            }
            if !query.is_empty() && !ci_contains(p.name(), query) {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_peds.push(i);
                let cat_label = PED_CATS.get(p.cat as usize).map(|&(l, _, _)| l).unwrap_or("Ped");
                rows.push(Row::action(p.name()).detail(cat_label));
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching peds").id("none"));
        }
        rows
    }

    pub fn wardrobe_main_page(&self) -> Page {
        let lock_count = [
            self.locks.head,
            self.locks.torso,
            self.locks.legs,
            self.locks.shoes,
            self.locks.accessories,
        ]
        .iter()
        .filter(|&&b| b)
        .count();
        Page::new(
            PAGE_WARDROBE_MAIN,
            "Wardrobe (6,311) & Randomizer",
            alloc::vec![
                Row::action("Randomize Outfit (Respects Locks)")
                    .id("wd_randomize")
                    .detail("REROLL")
                    .description("Picks a fresh random item for every unlocked slot (Hair, Hat, Glasses, Top, Jacket, Legs, Shoes)."),
                Row::submenu("Per-Slot Wardrobe Locks")
                    .id("wd_locks")
                    .detail(format!("{lock_count}/5 locked"))
                    .description("Lock Head, Torso, Legs, Shoes, or Accessories so randomization keeps them."),
                Row::submenu("Search All 6,311 Wardrobe Items")
                    .id("wd_all")
                    .detail(format!("{}", WARDROBE_ITEMS.len()))
                    .description("Search every clothing, hair, tattoo, and accessory item."),
                Row::submenu("Clothing Categories (31)")
                    .id("wd_clothing")
                    .description("Browse tops, jackets, pants, shorts, shoes, hats, masks, glasses, jewelry, outfits."),
                Row::submenu("Hair & Body Categories (12)")
                    .id("wd_body")
                    .description("Browse hairstyles, hair color, facial hair, eyebrows, makeup, nails, tattoos, piercings."),
                Row::action("Restore Default Protagonist Outfit")
                    .id("wd_restore")
                    .description("Re-equips Jason or Lucia's default body and outfit items."),
            ],
        )
        .key("wardrobe")
    }

    fn wardrobe_locks_page(&self) -> Page {
        Page::new(
            PAGE_WARDROBE_LOCKS,
            "Per-Slot Wardrobe Locks",
            alloc::vec![
                Row::toggle("Lock Head (Hair & Hats)", self.locks.head).id("lock_head"),
                Row::toggle("Lock Torso (Tops & Jackets)", self.locks.torso).id("lock_torso"),
                Row::toggle("Lock Legs (Pants, Shorts, Skirts)", self.locks.legs).id("lock_legs"),
                Row::toggle("Lock Shoes (Footwear)", self.locks.shoes).id("lock_shoes"),
                Row::toggle("Lock Accessories (Glasses & Gear)", self.locks.accessories).id("lock_acc"),
            ],
        )
        .key("wardrobe_locks")
    }

    fn wardrobe_cats_page(&self, group: u8) -> Page {
        let mut rows = Vec::new();
        for (i, &(label, grp)) in WARDROBE_CATS.iter().enumerate() {
            if grp != group {
                continue;
            }
            let count = WARDROBE_ITEMS.iter().filter(|it| it.cat == i as u8).count();
            rows.push(Row::submenu(label).detail(format!("{count}")));
        }
        let title = if group == 0 {
            "Wardrobe: Clothing (31)"
        } else {
            "Wardrobe: Hair & Body (12)"
        };
        Page::new(PAGE_WARDROBE_CATS, title, rows).key("wardrobe_cats")
    }

    fn build_wardrobe_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_wardrobe.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, it) in WARDROBE_ITEMS.iter().enumerate() {
            if let Some(c) = self.wardrobe_cat_filter {
                if it.cat != c {
                    continue;
                }
            }
            let name = it.name();
            let var = it.variant();
            if !query.is_empty() && !ci_contains(name, query) && !ci_contains(var, query) {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_wardrobe.push(i);
                let label = if var.is_empty() {
                    String::from(name)
                } else {
                    format!("{name} ({var})")
                };
                let gtag = match it.gender {
                    1 => "M",
                    2 => "F",
                    _ => "U",
                };
                let cat = WARDROBE_CATS.get(it.cat as usize).map(|&(l, _)| l).unwrap_or("");
                rows.push(Row::action(label).detail(format!("{gtag} {cat}")));
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching wardrobe items").id("none"));
        }
        rows
    }

    fn randomize_wardrobe(&mut self, g: &Game<'_>) -> Result<()> {
        self.rng_state ^= g.now_ms().wrapping_mul(0x9E37_79B9);
        // 7 non-conflicting slots: (lock_flag, allowed category indices)
        let slots: [(bool, &[u8]); 7] = [
            (self.locks.head, &[31]),              // Hair
            (self.locks.head, &[17]),              // Hat
            (self.locks.accessories, &[20]),       // Glasses
            (self.locks.torso, &[0, 1, 2, 3]),     // Top
            (self.locks.torso, &[4]),              // Jacket
            (self.locks.legs, &[10, 11, 12, 14]),  // Legs
            (self.locks.shoes, &[15]),             // Shoes
        ];
        let mut picks = Vec::new();
        for &(locked, cats) in &slots {
            if locked {
                continue;
            }
            let count = WARDROBE_ITEMS
                .iter()
                .filter(|it| cats.contains(&it.cat) && it.hash != 0)
                .count();
            if count == 0 {
                continue;
            }
            let target = (splitmix64(&mut self.rng_state) as usize) % count;
            if let Some(it) = WARDROBE_ITEMS
                .iter()
                .filter(|it| cats.contains(&it.cat) && it.hash != 0)
                .nth(target)
            {
                picks.push(it.hash);
            }
        }
        if picks.is_empty() {
            let _ = g.notify("All wardrobe slots are locked!");
            return Ok(());
        }
        let n = picks.len();
        equip_wardrobe_hashes(g, &picks, format!("Randomized {n} unlocked wardrobe slot(s)"))
    }

    pub fn scenario_cats_page(&self) -> Page {
        let mut rows = alloc::vec![
            Row::action("Stop Current Scenario")
                .id("scen_stop")
                .detail("STOP")
                .description("Immediately cancels any running scenario on the player ped."),
            Row::submenu("Search All 742 Scenarios")
                .id("scen_all")
                .detail(format!("{}", SCENARIOS.len()))
                .description("Search every registry-verified GTA VI 1.0.2.1 scenario."),
        ];
        for &(label, count) in SCENARIO_CATS.iter() {
            rows.push(Row::submenu(label).detail(format!("{count}")));
        }
        Page::new(PAGE_SCENARIO_CATS, "Scenarios (742)", rows).key("scenarios")
    }

    fn build_scenario_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_scenarios.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, s) in SCENARIOS.iter().enumerate() {
            if let Some(c) = self.scenario_cat_filter {
                if s.cat != c {
                    continue;
                }
            }
            if !query.is_empty() && !ci_contains(s.name(), query) {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_scenarios.push(i);
                rows.push(Row::action(s.name()).detail(format!("0x{:08X}", s.hash)));
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching scenarios").id("none"));
        }
        rows
    }

    pub fn anim_main_page(&self) -> Page {
        let mut rows = alloc::vec![
            Row::action("Stop Animation")
                .id("anim_stop")
                .detail("STOP")
                .description("Stops active scripted animation & unloads dictionary."),
            Row::action("Custom Anim (dict:clip or 0xDict:0xClip)")
                .id("anim_custom")
                .detail("INPUT")
                .description("Stream and play any animation dictionary + clip via PLAY_ENTITY_SCRIPTED_ANIM."),
            Row::toggle("Loop Animation", self.anim_loop).id("anim_loop").no_remember(),
            Row::toggle("Upper Body Only (Movable)", self.anim_upper_body).id("anim_upper").no_remember(),
            Row::toggle("Freeze / Hold Last Frame", self.anim_freeze).id("anim_freeze").no_remember(),
            Row::float("Playback Speed", f64::from(self.anim_speed), 0.25, 2.5, 0.25)
                .id("anim_speed")
                .detail("x")
                .no_remember(),
            Row::submenu("All 48 Curated Animations (Searchable)")
                .id("anim_all")
                .detail(format!("{}", ANIM_PRESETS.len())),
        ];
        for (i, &label) in ANIM_CATS.iter().enumerate() {
            let count = ANIM_PRESETS.iter().filter(|a| a.cat == i as u8).count();
            rows.push(Row::submenu(label).detail(format!("{count}")));
        }
        Page::new(PAGE_ANIM_MAIN, "Animation Player (48+)", rows).key("anim_player")
    }

    fn build_anim_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_anims.clear();
        let mut rows = Vec::new();
        for (i, a) in ANIM_PRESETS.iter().enumerate() {
            if let Some(c) = self.anim_cat_filter {
                if a.cat != c {
                    continue;
                }
            }
            if !query.is_empty() && !ci_contains(a.name(), query) && !ci_contains(a.tag(), query) {
                continue;
            }
            self.listed_anims.push(i);
            rows.push(Row::action(a.name()).detail(a.tag()));
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching animations").id("none"));
        }
        rows
    }

    pub fn training_fitness_page(&self) -> Page {
        let mut rows = Vec::new();
        for (i, def) in FITNESS_SKILLS.iter().enumerate() {
            rows.push(
                Row::int(def.label, i64::from(self.fitness.values[i]), 0, 100, 5)
                    .id(def.id)
                    .detail("/100")
                    .description(def.desc),
            );
        }
        rows.push(
            Row::action("Max All Training & Fitness (100)")
                .id("fit_max_all")
                .detail("MAX")
                .description("Sets all 8 training & fitness levels to 100."),
        );
        rows.push(
            Row::action("Reset Fitness to Default (50)")
                .id("fit_reset")
                .detail("50")
                .description("Resets all 8 training & fitness levels to 50."),
        );
        Page::new(PAGE_TRAINING_FITNESS, "Training & Fitness (8 Skills)", rows).key("training_fitness")
    }

    pub fn bank_stash_page(&self) -> Page {
        let (wallet, bank, stash) = accounts::read_balances();
        Page::new(
            PAGE_BANK_STASH,
            "Wallet / Bank / Stash Editor",
            alloc::vec![
                Row::action("Wallet Balance")
                    .id("bal_wallet")
                    .detail(crate::dollars_i64(wallet))
                    .description("Select to enter a custom exact Wallet cash amount."),
                Row::action("Bank Balance")
                    .id("bal_bank")
                    .detail(crate::dollars_i64(bank))
                    .description("Select to enter a custom Bank deposit amount."),
                Row::action("Stash Balance")
                    .id("bal_stash")
                    .detail(crate::dollars_i64(stash))
                    .description("Select to enter a custom Stash deposit amount."),
                Row::action("Bank: +$100,000").id("bank_add_100k"),
                Row::action("Bank: +$1,000,000").id("bank_add_1m"),
                Row::action("Stash: +$50,000").id("stash_add_50k"),
                Row::action("Stash: +$500,000").id("stash_add_500k"),
                Row::action("Transfer: Wallet -> Bank ($5,000)")
                    .id("xfer_w2b")
                    .description("Withdraws $5,000 from Wallet and deposits into Bank."),
                Row::action("Transfer: Bank -> Wallet ($5,000)")
                    .id("xfer_b2w")
                    .description("Withdraws $5,000 from Bank and deposits into Wallet."),
                Row::action("Transfer: Wallet -> Stash ($5,000)")
                    .id("xfer_w2s")
                    .description("Moves $5,000 from Wallet into Safehouse Stash."),
                Row::action("Transfer: Stash -> Wallet ($5,000)")
                    .id("xfer_s2w")
                    .description("Moves $5,000 from Safehouse Stash into Wallet."),
                Row::action("Refresh Balances").id("bal_refresh"),
            ],
        )
        .key("bank_stash")
    }

    pub fn selected(
        &mut self,
        g: &Game<'_>,
        menu: &mut Menu,
        page: u32,
        id: &str,
        story: &StoryFlowState,
    ) -> Result<()> {
        match (page, id) {
            (PAGE_PED_CATS, "ped_all") => {
                self.ped_cat_filter = None;
                let rows = self.build_ped_rows("");
                menu.push(
                    Page::new(PAGE_PED_LIST, "All 2,530 Peds", rows)
                        .with_search()
                        .key("ped_all_list"),
                );
            }
            (PAGE_PED_CATS, "ped_custom") => {
                let comp = self.ped_companion_mode;
                if !comp && story.blocks_model_swap(g) {
                    return Ok(());
                }
                menu.close();
                g.ask_text("Ped Model Name or 0xHash", "", move |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Some((hash, label)) = crate::data::parse_model_or_name(&raw) else {
                        let _ = g.notify("Invalid ped model name or 0xHash");
                        return Ok(());
                    };
                    let model = Model::from_hash(hash);
                    if !viper::commands::is_model_valid(g, model) {
                        let _ = g.notify(&format!("Unknown ped model: {label}"));
                        return Ok(());
                    }
                    if comp {
                        crate::spawn_companion(g, Some(model))
                    } else {
                        crate::switch_character(g, model, String::from(label))
                    }
                })?;
            }

            (PAGE_WARDROBE_MAIN, "wd_randomize") => self.randomize_wardrobe(g)?,
            (PAGE_WARDROBE_MAIN, "wd_locks") => menu.push(self.wardrobe_locks_page()),
            (PAGE_WARDROBE_MAIN, "wd_all") => {
                self.wardrobe_cat_filter = None;
                let rows = self.build_wardrobe_rows("");
                menu.push(
                    Page::new(PAGE_WARDROBE_LIST, "All 6,311 Wardrobe Items", rows)
                        .with_search()
                        .key("wd_all_list"),
                );
            }
            (PAGE_WARDROBE_MAIN, "wd_clothing") => {
                self.wardrobe_group = 0;
                menu.push(self.wardrobe_cats_page(0));
            }
            (PAGE_WARDROBE_MAIN, "wd_body") => {
                self.wardrobe_group = 1;
                menu.push(self.wardrobe_cats_page(1));
            }
            (PAGE_WARDROBE_MAIN, "wd_restore") => crate::restore_default_body_outfit(g)?,

            (PAGE_SCENARIO_CATS, "scen_stop") => {
                stop_scenario_or_anim(g, &mut self.last_anim_dict, &mut self.last_anim_clip)?;
                let _ = g.notify("Scenario stopped");
            }
            (PAGE_SCENARIO_CATS, "scen_all") => {
                self.scenario_cat_filter = None;
                let rows = self.build_scenario_rows("");
                menu.push(
                    Page::new(PAGE_SCENARIO_LIST, "All 742 Scenarios", rows)
                        .with_search()
                        .key("scen_all_list"),
                );
            }

            (PAGE_ANIM_MAIN, "anim_stop") => {
                stop_scenario_or_anim(g, &mut self.last_anim_dict, &mut self.last_anim_clip)?;
                let _ = g.notify("Animation stopped");
            }
            (PAGE_ANIM_MAIN, "anim_custom") => {
                let (lp, ub, fr, sp) = (self.anim_loop, self.anim_upper_body, self.anim_freeze, self.anim_speed);
                menu.close();
                g.ask_text("Custom Anim (dict:clip or 0xDict:0xClip)", "", move |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Some((d_str, c_str)) = raw.split_once(':').or_else(|| raw.split_once(' ')) else {
                        let _ = g.notify("Format: dict:clip (e.g. amb@world:idle)");
                        return Ok(());
                    };
                    let (Some(dh), Some(ch)) = (
                        crate::data::parse_u32_or_joaat(d_str),
                        crate::data::parse_u32_or_joaat(c_str),
                    ) else {
                        let _ = g.notify("Invalid dict or clip name/hash");
                        return Ok(());
                    };
                    play_custom_anim_dict_clip(g, dh, ch, raw, lp, ub, fr, sp)
                })?;
            }
            (PAGE_ANIM_MAIN, "anim_all") => {
                self.anim_cat_filter = None;
                let rows = self.build_anim_rows("");
                menu.push(
                    Page::new(PAGE_ANIM_LIST, "All 48 Animations", rows)
                        .with_search()
                        .key("anim_all_list"),
                );
            }

            (PAGE_TRAINING_FITNESS, "fit_max_all" | "fit_reset") => {
                let val = if id == "fit_max_all" { 100 } else { 50 };
                for i in 0..8 {
                    self.fitness.values[i] = val;
                    let _ = apply_skill_level(g, i, val);
                }
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.training_fitness_page().rows);
                }
                let _ = g.notify(&format!("All 8 Training & Fitness skills set to {val}/100"));
            }

            (PAGE_BANK_STASH, "bal_wallet") => {
                menu.close();
                g.ask_text("Set Exact Wallet Amount ($)", "", |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Ok(amt) = raw.trim().replace(',', "").replace('$', "").parse::<i64>() else {
                        let _ = g.notify("Enter a valid dollar amount");
                        return Ok(());
                    };
                    crate::set_wallet_cash(g, amt)
                })?;
            }
            (PAGE_BANK_STASH, "bal_bank") => {
                menu.close();
                g.ask_text("Add Amount to Bank ($)", "", |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Ok(amt) = raw.trim().replace(',', "").replace('$', "").parse::<i64>() else {
                        let _ = g.notify("Enter a valid dollar amount");
                        return Ok(());
                    };
                    let res = accounts::add_to_slot(accounts::SLOT_BANK_PRIMARY, amt)
                        .or_else(|_| accounts::add_to_slot(accounts::SLOT_BANK_ALT, amt));
                    match res {
                        Ok(q) => { let _ = g.notify(&format!("Deposited {} into Bank", crate::dollars_i64(q))); }
                        Err(_) => { let _ = g.notify("Bank slot refused deposit on this save (try Stash or Wallet)"); }
                    }
                    Ok(())
                })?;
            }
            (PAGE_BANK_STASH, "bal_stash") => {
                menu.close();
                g.ask_text("Add Amount to Stash ($)", "", |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Ok(amt) = raw.trim().replace(',', "").replace('$', "").parse::<i64>() else {
                        let _ = g.notify("Enter a valid dollar amount");
                        return Ok(());
                    };
                    match accounts::add_to_slot(accounts::SLOT_STASH, amt) {
                        Ok(q) => { let _ = g.notify(&format!("Added {} to Stash", crate::dollars_i64(q))); }
                        Err(_) => { let _ = g.notify("Stash slot refused deposit"); }
                    }
                    Ok(())
                })?;
            }
            (PAGE_BANK_STASH, "bank_add_100k" | "bank_add_1m") => {
                let amt = if id == "bank_add_100k" { 100_000 } else { 1_000_000 };
                let res = accounts::add_to_slot(accounts::SLOT_BANK_PRIMARY, amt)
                    .or_else(|_| accounts::add_to_slot(accounts::SLOT_BANK_ALT, amt));
                match res {
                    Ok(q) => { let _ = g.notify(&format!("Deposited {} to Bank", crate::dollars_i64(q))); }
                    Err(_) => { let _ = g.notify("Bank slot refused deposit on this save"); }
                }
            }
            (PAGE_BANK_STASH, "stash_add_50k" | "stash_add_500k") => {
                let amt = if id == "stash_add_50k" { 50_000 } else { 500_000 };
                match accounts::add_to_slot(accounts::SLOT_STASH, amt) {
                    Ok(q) => { let _ = g.notify(&format!("Added {} to Stash", crate::dollars_i64(q))); }
                    Err(_) => { let _ = g.notify("Stash slot refused deposit"); }
                }
            }
            (PAGE_BANK_STASH, "xfer_w2b") => {
                if accounts::remove_from_slot(accounts::SLOT_WALLET, 5_000).is_ok() {
                    if accounts::add_to_slot(accounts::SLOT_BANK_PRIMARY, 5_000)
                        .or_else(|_| accounts::add_to_slot(accounts::SLOT_BANK_ALT, 5_000))
                        .is_ok()
                    {
                        let _ = g.notify("Transferred $5,000: Wallet -> Bank");
                    } else {
                        let _ = g.player().and_then(|p| p.give_cash(5_000));
                        let _ = g.notify("Bank slot refused deposit; refunded Wallet");
                    }
                } else {
                    let _ = g.notify("Need at least $5,000 in Wallet");
                }
            }
            (PAGE_BANK_STASH, "xfer_b2w") => {
                if accounts::remove_from_slot(accounts::SLOT_BANK_PRIMARY, 5_000)
                    .or_else(|_| accounts::remove_from_slot(accounts::SLOT_BANK_ALT, 5_000))
                    .is_ok()
                {
                    let _ = g.player().and_then(|p| p.give_cash(5_000));
                    let _ = g.notify("Transferred $5,000: Bank -> Wallet");
                } else {
                    let _ = g.notify("Bank withdrawal unavailable or insufficient funds");
                }
            }
            (PAGE_BANK_STASH, "xfer_w2s") => {
                if accounts::remove_from_slot(accounts::SLOT_WALLET, 5_000).is_ok() {
                    if accounts::add_to_slot(accounts::SLOT_STASH, 5_000).is_ok() {
                        let _ = g.notify("Transferred $5,000: Wallet -> Stash");
                    } else {
                        let _ = g.player().and_then(|p| p.give_cash(5_000));
                        let _ = g.notify("Stash refused deposit; refunded Wallet");
                    }
                } else {
                    let _ = g.notify("Need at least $5,000 in Wallet");
                }
            }
            (PAGE_BANK_STASH, "xfer_s2w") => {
                if accounts::remove_from_slot(accounts::SLOT_STASH, 5_000).is_ok() {
                    let _ = g.player().and_then(|p| p.give_cash(5_000));
                    let _ = g.notify("Transferred $5,000: Stash -> Wallet");
                } else {
                    let _ = g.notify("Need at least $5,000 in Stash");
                }
            }
            (PAGE_BANK_STASH, "bal_refresh") => {
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.bank_stash_page().rows);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(
        &mut self,
        g: &Game<'_>,
        menu: &mut Menu,
        page: u32,
        row: usize,
        story: &StoryFlowState,
    ) -> Result<()> {
        match page {
            PAGE_PED_CATS => {
                if let Some(ci) = row.checked_sub(3) {
                    if let Some(&(label, _, _)) = PED_CATS.get(ci) {
                        self.ped_cat_filter = Some(ci as u8);
                        let rows = self.build_ped_rows("");
                        menu.push(
                            Page::new(PAGE_PED_LIST, label, rows)
                                .with_search()
                                .key("ped_cat_list"),
                        );
                    }
                }
            }
            PAGE_PED_LIST => {
                if let Some(&idx) = self.listed_peds.get(row) {
                    let p = &PED_CATALOG[idx];
                    let model = Model::from_hash(p.hash);
                    if self.ped_companion_mode {
                        crate::spawn_companion(g, Some(model))?;
                    } else {
                        if story.blocks_model_swap(g) {
                            return Ok(());
                        }
                        crate::switch_character(g, model, String::from(p.name()))?;
                    }
                    menu.close();
                }
            }
            PAGE_WARDROBE_CATS => {
                // Find the `row`-th category belonging to `self.wardrobe_group`.
                let mut seen = 0usize;
                for (i, &(label, grp)) in WARDROBE_CATS.iter().enumerate() {
                    if grp != self.wardrobe_group {
                        continue;
                    }
                    if seen == row {
                        self.wardrobe_cat_filter = Some(i as u8);
                        let rows = self.build_wardrobe_rows("");
                        menu.push(
                            Page::new(PAGE_WARDROBE_LIST, label, rows)
                                .with_search()
                                .key("wd_cat_list"),
                        );
                        break;
                    }
                    seen += 1;
                }
            }
            PAGE_WARDROBE_LIST => {
                if let Some(&idx) = self.listed_wardrobe.get(row) {
                    let it = &WARDROBE_ITEMS[idx];
                    equip_wardrobe_hashes(g, &[it.hash], format!("Equipped {}", it.name()))?;
                }
            }
            PAGE_SCENARIO_CATS => {
                if let Some(ci) = row.checked_sub(2) {
                    if let Some(&(label, _)) = SCENARIO_CATS.get(ci) {
                        self.scenario_cat_filter = Some(ci as u8);
                        let rows = self.build_scenario_rows("");
                        menu.push(
                            Page::new(PAGE_SCENARIO_LIST, label, rows)
                                .with_search()
                                .key("scen_cat_list"),
                        );
                    }
                }
            }
            PAGE_SCENARIO_LIST => {
                if let Some(&idx) = self.listed_scenarios.get(row) {
                    let s = &SCENARIOS[idx];
                    play_scenario_hash(g, s.hash, s.name())?;
                    menu.close();
                }
            }
            PAGE_ANIM_MAIN => {
                if let Some(ci) = row.checked_sub(7) {
                    if let Some(&label) = ANIM_CATS.get(ci) {
                        self.anim_cat_filter = Some(ci as u8);
                        let rows = self.build_anim_rows("");
                        menu.push(
                            Page::new(PAGE_ANIM_LIST, label, rows)
                                .with_search()
                                .key("anim_cat_list"),
                        );
                    }
                }
            }
            PAGE_ANIM_LIST => {
                if let Some(&idx) = self.listed_anims.get(row) {
                    let a = &ANIM_PRESETS[idx];
                    play_scenario_hash(g, a.hash, a.name())?;
                    menu.close();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn search(&mut self, menu: &mut Menu, page: u32, text: &str) -> Result<()> {
        let rows = match page {
            PAGE_PED_LIST => self.build_ped_rows(text),
            PAGE_WARDROBE_LIST => self.build_wardrobe_rows(text),
            PAGE_SCENARIO_LIST => self.build_scenario_rows(text),
            PAGE_ANIM_LIST => self.build_anim_rows(text),
            _ => return Ok(()),
        };
        if let Some(p) = menu.page_mut() {
            p.set_rows(rows);
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        match (page, id) {
            (PAGE_PED_CATS, "ped_mode") => {
                self.ped_companion_mode = on;
                let _ = g.notify(if on {
                    "Ped Catalog mode: Spawn Companion"
                } else {
                    "Ped Catalog mode: Switch Player Model"
                });
            }
            (PAGE_WARDROBE_LOCKS, "lock_head") => self.locks.head = on,
            (PAGE_WARDROBE_LOCKS, "lock_torso") => self.locks.torso = on,
            (PAGE_WARDROBE_LOCKS, "lock_legs") => self.locks.legs = on,
            (PAGE_WARDROBE_LOCKS, "lock_shoes") => self.locks.shoes = on,
            (PAGE_WARDROBE_LOCKS, "lock_acc") => self.locks.accessories = on,
            (PAGE_ANIM_MAIN, "anim_loop") => self.anim_loop = on,
            (PAGE_ANIM_MAIN, "anim_upper") => self.anim_upper_body = on,
            (PAGE_ANIM_MAIN, "anim_freeze") => self.anim_freeze = on,
            _ => {}
        }
        Ok(())
    }

    pub fn changed(&mut self, g: &Game<'_>, page: u32, id: &str, value: RowValue) -> Result<()> {
        match (page, id, value) {
            (PAGE_ANIM_MAIN, "anim_speed", RowValue::Float(v)) => {
                self.anim_speed = (v as f32).clamp(0.25, 2.5);
            }
            (PAGE_TRAINING_FITNESS, id, RowValue::Int(v)) => {
                if let Some(idx) = FITNESS_SKILLS.iter().position(|s| s.id == id) {
                    let lvl = (v as i32).clamp(0, 100);
                    self.fitness.values[idx] = lvl;
                    let _ = apply_skill_level(g, idx, lvl);
                    let _ = g.notify(&format!("{}: {lvl}/100", FITNESS_SKILLS[idx].label));
                }
            }
            _ => {}
        }
        Ok(())
    }
}
