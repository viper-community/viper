//! No Hunger Mod (`viper_no_hunger` v0.2.1): disables hunger, fatigue, overfed, sickness,
//! and stamina decay so your character stays well-fed and energized without micro-managing food.
//!
//! Default key (rebindable in VIper's Key Bindings tab or `mods/viper_no_hunger.toml`):
//! - **F10**: Open the No Hunger Mod menu
//!
//! Verified GTA VI (build 1.0.2.1) natives & engine addresses used:
//! - `PED::_RESTORE_PED_STAMINA` (`0x76405DE098A97F2F`, RVA `0x04BD54C0`)
//! - `PED::_GET_PED_STAMINA` (`0x76C5574A88A5E358`, RVA `0x04BCD8D0`)
//! - `PED::_GET_PED_MAX_STAMINA` (`0x49EC11AA34BD501D`, RVA `0x04BCD340`)
//! - `PED::_SET_STAMINA_DEPLETION_MULTIPLIER` (`0x7A276DB410A5C2DD`, RVA `0x04BDB850`)
//! - `PED::_SET_STAMINA_RECHARGE_MULTIPLIER` (`0xC5754B5BCBA36066`, RVA `0x04BDB8B0`)
//! - `ATTRIBUTE::GET_ATTRIBUTE_RANK` (`0xD6FBF21F5B371DC1`, RVA `0x04BF3BE0`)
//! - `ATTRIBUTE::SET_ATTRIBUTE_BASE_RANK` (`0xA2B82B1AA25ED1FD`, RVA `0x04BF8600`)
//! - `PLAYER::GET_PLAYER_INDEX` (`0x26A8372BB81C7A4F`, RVA `0x04501320`)
//! - `PLAYER::VI_GET_PLAYER_CHARACTER_HASH` (`0x6BB683FC651CCE47`, RVA `0x04500A90`)
//! - `_UNNAMED::_0x0CDE8ACB5D22736D` (`0x0CDE8ACB5D22736D`, RVA `0x045011F0`, char hash -> stat slot)
//! - `_UNNAMED::_0x5BEA2E0B99571F5A` (`0x5BEA2E0B99571F5A`, RVA `0x04BF3C60`, get character attribute)
//! - `_UNNAMED::_0xC9441974E6FA0BD7` (`0xC9441974E6FA0BD7`, RVA `0x04BF8730`, set character attribute + UI event 0x233)
//! - `CONFIG_FLAG_INFINITE_STAMINA` (`540`, via `Player::set_infinite_stamina`)
//! - `CStatsMgr` direct setters (bypassing script-context gate after `STAT_ID_IS_VALID` check):
//!   - `parse_stat_id`: `0x140CA35D0` (RVA `0x00CA35D0`)
//!   - `CStatsMgr_SetInt`: `0x14332F990` (RVA `0x0332F990`)
//!   - `CStatsMgr_SetFloat`: `0x14332F9D0` (RVA `0x0332F9D0`)
//!   - `CStatsMgr_SetBool`: `0x14332FA20` (RVA `0x0332FA20`)

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::stats::Stat;
use viper::{Flow, Game, Key, Mod, Result};
use viper_rt::command::{self as raw, Args, Handle};
use viper_rt::link::game_addr;

viper::register!(register);

// Verified GTA VI native hashes (build 1.0.2.1; resolved dynamically via index_running_game).
const HASH_RESTORE_PED_STAMINA: u64 = 0x7640_5DE0_98A9_7F2F;
const HASH_GET_PED_STAMINA: u64 = 0x76C5_574A_88A5_E358;
const HASH_GET_PED_MAX_STAMINA: u64 = 0x49EC_11AA_34BD_501D;
const HASH_SET_STAMINA_DEPLETION_MULT: u64 = 0x7A27_6DB4_10A5_C2DD;
const HASH_SET_STAMINA_RECHARGE_MULT: u64 = 0xC575_4B5B_CBA3_6066;
const HASH_GET_ATTRIBUTE_RANK: u64 = 0xD6FB_F21F_5B37_1DC1;
const HASH_SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B8_2B1A_A25E_D1FD;
const HASH_GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const HASH_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB6_83FC_651C_CE47;
const HASH_GET_CHAR_STAT_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const HASH_GET_CHAR_ATTRIBUTE_POINTS: u64 = 0x5BEA_2E0B_9957_1F5A;
const HASH_SET_CHAR_ATTRIBUTE_POINTS: u64 = 0xC944_1974_E6FA_0BD7;

// Verified fallback RVAs in game_scarlett_master.exe (build 1.0.2.1).
const RVA_PARSE_STAT_ID: u32 = 0x00CA_35D0;
const RVA_STATS_SET_INT: u32 = 0x0332_F990;
const RVA_STATS_SET_FLOAT: u32 = 0x0332_F9D0;
const RVA_STATS_SET_BOOL: u32 = 0x0332_FA20;

// Verified GTA VI 1.0.2.1 ePedAttribute enum (37 entries, 0..0x25, .rdata @ 0x146530D20,
// parEnumData @ 0x146D30BE8).
// Note: SA_Hunger (#9), SA_Fatigued (#10), SA_Overfed (#15), and SA_Sickness (#16) are
// negative status attributes: 0 = clear / well-fed, 100 = starving / fatigued / sick.
const ATTR_HEALTH: i32 = 0; // PA_Health
const ATTR_STAMINA: i32 = 1; // PA_Stamina
const ATTR_MELEE_STAMINA: i32 = 2; // PA_MeleeStamina
const ATTR_HUNGER: i32 = 9; // SA_Hunger (0 = not hungry / satiated, 100 = starving)
const ATTR_FATIGUE: i32 = 10; // SA_Fatigued (0 = rested)
const ATTR_BODY_WEIGHT: i32 = 14; // SA_BodyWeight (0..100, 50 = well-fed/ideal)
const ATTR_OVERFED: i32 = 15; // SA_Overfed (0 = not overfed)
const ATTR_SICKNESS: i32 = 16; // SA_Sickness (0 = healthy)
const ATTR_HEALTH_REGEN: i32 = 24; // PA_HealthRegeneration (0..100)
const ATTR_STAMINA_REGEN: i32 = 25; // PA_StaminaRegeneration (0..100)
const ATTR_MELEE_STAMINA_REGEN: i32 = 26; // PA_MeleeStaminaRegeneration (0..100)
const ATTR_SPECIAL_ABILITY_REGEN: i32 = 27; // PA_SpecialAbilityRegeneration (0..100)

// Verified protagonist fitness WEIGHT stat (0x1410D5E10 -> 0x143316210) for diagnostic logging.
const CHAR_HASH_PROTAG_B: u32 = 0xD058_819F;
const SCOPE_PROTAG_A: u32 = 0x2535_0E5C;
const SCOPE_PROTAG_B: u32 = 0xB363_4B85;
const STAT_BASE_FITNESS_LEVEL: u32 = 0x29BF_0DEE;
const ITEM_WEIGHT: u32 = 0x9C0E_774C;

const PAGE_MAIN: u32 = 0;

const ROW_ENABLED: usize = 0;
const ROW_REFILL_NOW: usize = 1;

#[derive(Clone, Copy)]
enum StatKind {
    Int(i32),
    Float(f32),
    Bool(bool),
}

struct DiscoveredStat {
    stat: Stat,
    kind: StatKind,
    inverted: bool,
}

struct Natives {
    resolved: bool,
    restore_stamina: Option<usize>,
    get_stamina: Option<usize>,
    get_max_stamina: Option<usize>,
    set_depletion_mult: Option<usize>,
    set_recharge_mult: Option<usize>,
    get_attr_rank: Option<usize>,
    set_attr_base_rank: Option<usize>,
    get_player_index: Option<usize>,
    get_player_char_hash: Option<usize>,
    get_char_stat_id: Option<usize>,
    get_char_attr_pts: Option<usize>,
    set_char_attr_pts: Option<usize>,
}

impl Natives {
    const fn new() -> Self {
        Self {
            resolved: false,
            restore_stamina: None,
            get_stamina: None,
            get_max_stamina: None,
            set_depletion_mult: None,
            set_recharge_mult: None,
            get_attr_rank: None,
            set_attr_base_rank: None,
            get_player_index: None,
            get_player_char_hash: None,
            get_char_stat_id: None,
            get_char_attr_pts: None,
            set_char_attr_pts: None,
        }
    }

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
        self.restore_stamina = find(HASH_RESTORE_PED_STAMINA);
        self.get_stamina = find(HASH_GET_PED_STAMINA);
        self.get_max_stamina = find(HASH_GET_PED_MAX_STAMINA);
        self.set_depletion_mult = find(HASH_SET_STAMINA_DEPLETION_MULT);
        self.set_recharge_mult = find(HASH_SET_STAMINA_RECHARGE_MULT);
        self.get_attr_rank = find(HASH_GET_ATTRIBUTE_RANK);
        self.set_attr_base_rank = find(HASH_SET_ATTRIBUTE_BASE_RANK);
        self.get_player_index = find(HASH_GET_PLAYER_INDEX);
        self.get_player_char_hash = find(HASH_VI_GET_PLAYER_CHARACTER_HASH);
        self.get_char_stat_id = find(HASH_GET_CHAR_STAT_ID);
        self.get_char_attr_pts = find(HASH_GET_CHAR_ATTRIBUTE_POINTS);
        self.set_char_attr_pts = find(HASH_SET_CHAR_ATTRIBUTE_POINTS);
    }

    fn restore_stamina(&self, ped: Handle, amount: f32) {
        if let Some(h) = self.restore_stamina {
            let mut a = Args::new();
            a.handle(ped).f32(amount);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn get_stamina(&self, ped: Handle) -> Option<f32> {
        let h = self.get_stamina?;
        let mut a = Args::new();
        a.handle(ped);
        Some(unsafe { raw::invoke(h, &a, 1) }.f32())
    }

    fn get_max_stamina(&self, ped: Handle) -> Option<f32> {
        let h = self.get_max_stamina?;
        let mut a = Args::new();
        a.handle(ped);
        Some(unsafe { raw::invoke(h, &a, 1) }.f32())
    }

    fn set_stamina_depletion(&self, ped: Handle, mult: f32) {
        if let Some(h) = self.set_depletion_mult {
            let mut a = Args::new();
            a.handle(ped).f32(mult);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn set_stamina_recharge(&self, ped: Handle, mult: f32) {
        if let Some(h) = self.set_recharge_mult {
            let mut a = Args::new();
            a.handle(ped).f32(mult);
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

    /// Resolves `(character_hash, character_stat_slot_id)` for the active protagonist.
    fn current_char_stat_id(&self) -> Option<(u32, i32)> {
        let h_pi = self.get_player_index?;
        let h_ch = self.get_player_char_hash?;
        let h_id = self.get_char_stat_id?;
        let player_idx = unsafe { raw::invoke(h_pi, &Args::new(), 1) }.i32();
        let mut a = Args::new();
        a.i32(player_idx);
        let char_hash = unsafe { raw::invoke(h_ch, &a, 1) }.i32();
        let mut b = Args::new();
        b.i32(char_hash);
        let stat_id = unsafe { raw::invoke(h_id, &b, 1) }.i32();
        Some((char_hash as u32, stat_id))
    }

    fn get_char_attr_pts(&self, char_stat_id: i32, attr: i32) -> Option<i32> {
        let h = self.get_char_attr_pts?;
        let mut a = Args::new();
        a.u32(char_stat_id as u32).i32(attr);
        Some(unsafe { raw::invoke(h, &a, 1) }.i32())
    }

    fn set_char_attr_pts(&self, char_stat_id: i32, attr: i32, val: i32) {
        if let Some(h) = self.set_char_attr_pts {
            let mut a = Args::new();
            a.i32(char_stat_id).i32(attr).i32(val);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    /// Writes an attribute via `SET_CHAR_ATTR_POINTS` (`0xC9441974E6FA0BD7`) when available
    /// (which updates `char_data[attr]`, calls `SET_ATTRIBUTE_BASE_RANK`, and broadcasts UI event
    /// `0x233`), falling back to `SET_ATTRIBUTE_BASE_RANK` if character slot is unavailable.
    fn set_attr(&self, ped: Handle, char_info: Option<(u32, i32)>, attr: i32, val: i32) {
        if let Some((_, cid)) = char_info {
            self.set_char_attr_pts(cid, attr, val);
        } else {
            self.set_attr_base_rank(ped, attr, val);
        }
    }
}

/// Writes a stat directly through `CStatsMgr` after verifying `Stat::exists(g)` via
/// `STAT_ID_IS_VALID`. Bypasses the script-thread gate in `STAT_ID_SET_*`.
fn write_stat_direct(g: &Game<'_>, stat: Stat, kind: StatKind) -> bool {
    if !stat.exists(g) {
        return false;
    }
    let raw_id: [u32; 4] = [stat.base, stat.item, stat.scope, u32::MAX];
    let mut parsed: [u32; 3] = [0; 3];
    // SAFETY: `parse_stat_id` (0x140CA35D0) and `CStatsMgr_Set*` (0x14332F990/9D0/A20)
    // verified in game_scarlett_master.exe; `stat.exists(g)` confirmed the stat manager
    // is live and this stat ID is registered.
    unsafe {
        let parse_fn: extern "C" fn(*const [u32; 4], *mut [u32; 3]) =
            core::mem::transmute(game_addr(RVA_PARSE_STAT_ID));
        parse_fn(&raw_id, &mut parsed);

        match kind {
            StatKind::Int(v) => {
                let set_fn: extern "C" fn(*const [u32; 3], i32, u64) -> bool =
                    core::mem::transmute(game_addr(RVA_STATS_SET_INT));
                set_fn(&parsed, v, 1)
            }
            StatKind::Float(v) => {
                let set_fn: extern "C" fn(*const [u32; 3], f32, u64) -> bool =
                    core::mem::transmute(game_addr(RVA_STATS_SET_FLOAT));
                set_fn(&parsed, v, 1)
            }
            StatKind::Bool(v) => {
                let set_fn: extern "C" fn(*const [u32; 3], u32, u64) -> bool =
                    core::mem::transmute(game_addr(RVA_STATS_SET_BOOL));
                set_fn(&parsed, v as u32, 1)
            }
        }
    }
}

struct State {
    enabled: bool,
    stats_probed: bool,
    discovered_stats: Vec<DiscoveredStat>,
    natives: Natives,
}

impl State {
    fn new() -> Self {
        Self {
            enabled: true,
            stats_probed: false,
            discovered_stats: Vec::new(),
            natives: Natives::new(),
        }
    }

    fn probe_stats(&mut self, g: &Game<'_>) {
        if self.stats_probed {
            return;
        }
        self.stats_probed = true;

        // Candidate hunger/nutrition/metabolism/wellbeing stats across global & story scopes.
        const BASES_POSITIVE: &[&str] = &[
            "NUTRITION",
            "PLAYER_NUTRITION",
            "SP0_NUTRITION",
            "SP1_NUTRITION",
            "WELLBEING",
            "ENERGY",
            "HYDRATION",
            "CALORIES",
            "METABOLISM",
            "SP0_STAMINA",
            "SP1_STAMINA",
            "STAMINA",
        ];
        const BASES_INVERTED: &[&str] = &[
            "HUNGER",
            "PLAYER_HUNGER",
            "SP0_HUNGER",
            "SP1_HUNGER",
            "FATIGUE",
            "PLAYER_FATIGUE",
            "THIRST",
            "STARVATION",
        ];
        const SCOPES: &[&str] = &["", "STORY", "SP", "SP0", "SP1"];

        let mut check_list = |names: &[&str], inverted: bool| {
            for &base in names {
                for &scope in SCOPES {
                    let s = Stat::named(base, "", scope);
                    if s.exists(g) {
                        let kind = if s.float(g).is_some() {
                            StatKind::Float(if inverted { 0.0 } else { 100.0 })
                        } else if s.int(g).is_some() {
                            StatKind::Int(if inverted { 0 } else { 100 })
                        } else {
                            StatKind::Bool(!inverted)
                        };
                        viper::log!("no-hunger: matched stat base={base} scope={scope}");
                        self.discovered_stats.push(DiscoveredStat {
                            stat: s,
                            kind,
                            inverted,
                        });
                    }
                }
            }
        };

        check_list(BASES_POSITIVE, false);
        check_list(BASES_INVERTED, true);
        viper::log!(
            "no-hunger: stat probe complete ({} live stats matched)",
            self.discovered_stats.len()
        );
    }

    fn apply_once(&mut self, g: &Game<'_>, force_restore: bool, verbose_log: bool) {
        self.natives.ensure();
        self.probe_stats(g);

        let Ok(me) = g.player() else { return };
        let Ok(ped_handle) = me.entity().handle() else { return };
        let char_info = self.natives.current_char_stat_id();

        // Keep stamina topped up with zero depletion.
        let _ = me.set_infinite_stamina(true);
        self.natives.set_stamina_depletion(ped_handle, 0.0);
        self.natives.set_stamina_recharge(ped_handle, 10.0);
        let max_stam = self.natives.get_max_stamina(ped_handle).unwrap_or(100.0).max(100.0);
        self.natives.restore_stamina(ped_handle, max_stam);

        let log_before = |attr: i32| -> (Option<i32>, Option<i32>) {
            if verbose_log {
                (
                    self.natives.get_attr_rank(ped_handle, attr),
                    char_info.and_then(|(_, cid)| self.natives.get_char_attr_pts(cid, attr)),
                )
            } else {
                (None, None)
            }
        };

        let b_hunger = log_before(ATTR_HUNGER);
        let b_weight = log_before(ATTR_BODY_WEIGHT);
        let b_hregen = log_before(ATTR_HEALTH_REGEN);

        // SA_Hunger (#9), SA_Fatigued (#10), SA_Overfed (#15), SA_Sickness (#16) are
        // negative status attributes: 0 = completely clear / not hungry / well-rested.
        self.natives.set_attr(ped_handle, char_info, ATTR_HUNGER, 0);
        self.natives.set_attr(ped_handle, char_info, ATTR_FATIGUE, 0);
        self.natives.set_attr(ped_handle, char_info, ATTR_OVERFED, 0);
        self.natives.set_attr(ped_handle, char_info, ATTR_SICKNESS, 0);

        // Keep SA_BodyWeight (#14) nourished (>= 50 = ideal/well-fed) so the player never
        // drops into underweight/hungry state.
        let cur_weight = self.natives.get_attr_rank(ped_handle, ATTR_BODY_WEIGHT).unwrap_or(0);
        if cur_weight < 50 || force_restore {
            let target_weight = if cur_weight < 50 { 50 } else { cur_weight };
            self.natives.set_attr(ped_handle, char_info, ATTR_BODY_WEIGHT, target_weight);
        }

        // Keep all 4 regeneration attributes (#24..#27) topped up to 100% so hunger never
        // stalls health/stamina/melee/focus recovery.
        self.natives.set_attr(ped_handle, char_info, ATTR_HEALTH_REGEN, 100);
        self.natives.set_attr(ped_handle, char_info, ATTR_STAMINA_REGEN, 100);
        self.natives.set_attr(ped_handle, char_info, ATTR_MELEE_STAMINA_REGEN, 100);
        self.natives.set_attr(ped_handle, char_info, ATTR_SPECIAL_ABILITY_REGEN, 100);

        // On explicit Instant Full Refill, also restore base stamina/melee/health.
        if force_restore {
            self.natives.set_attr(ped_handle, char_info, ATTR_STAMINA, 100);
            self.natives.set_attr(ped_handle, char_info, ATTR_MELEE_STAMINA, 100);
            self.natives.set_attr(ped_handle, char_info, ATTR_HEALTH, 100);
            if let Ok(max_hp) = me.max_health() {
                if let Ok(hp) = me.health() {
                    if hp > 0 && hp < max_hp {
                        let _ = me.set_health(max_hp);
                    }
                }
            }
        }

        if verbose_log {
            let a_hunger = log_before(ATTR_HUNGER);
            let a_weight = log_before(ATTR_BODY_WEIGHT);
            let a_hregen = log_before(ATTR_HEALTH_REGEN);
            let protag_scope = match char_info {
                Some((CHAR_HASH_PROTAG_B, _)) => SCOPE_PROTAG_B,
                _ => SCOPE_PROTAG_A,
            };
            let fit_weight = Stat::new(STAT_BASE_FITNESS_LEVEL, ITEM_WEIGHT, protag_scope).int(g);
            viper::log!(
                "no-hunger: applied (force={}, char={:?}, fit_weight={:?}) SA_Hunger(#9) {:?}->{:?}, SA_BodyWeight(#14) {:?}->{:?}, PA_HealthRegen(#24) {:?}->{:?}",
                force_restore,
                char_info,
                fit_weight,
                b_hunger,
                a_hunger,
                b_weight,
                a_weight,
                b_hregen,
                a_hregen
            );

            // Compact snapshot of all non-zero ePedAttribute slots (0..37)
            let mut summary = String::new();
            for attr in 0..37 {
                let r = self.natives.get_attr_rank(ped_handle, attr).unwrap_or(0);
                let pts = char_info
                    .and_then(|(_, cid)| self.natives.get_char_attr_pts(cid, attr))
                    .unwrap_or(0);
                if r != 0 || pts != 0 {
                    if !summary.is_empty() {
                        summary.push_str(", ");
                    }
                    summary.push_str(&format!("#{attr}:r{r}/p{pts}"));
                }
            }
            viper::log!("no-hunger: active attributes snapshot: [{summary}]");
        }

        for ds in &self.discovered_stats {
            let val = match ds.kind {
                StatKind::Int(_) => StatKind::Int(if ds.inverted { 0 } else { 100 }),
                StatKind::Float(_) => StatKind::Float(if ds.inverted { 0.0 } else { 100.0 }),
                StatKind::Bool(b) => StatKind::Bool(b),
            };
            let _ = write_stat_direct(g, ds.stat, val);
        }
    }

    fn restore_vanilla_multipliers(&mut self, g: &Game<'_>) {
        self.natives.ensure();
        if let Ok(me) = g.player() {
            let _ = me.set_infinite_stamina(false);
            if let Ok(ped_handle) = me.entity().handle() {
                self.natives.set_stamina_depletion(ped_handle, 1.0);
                self.natives.set_stamina_recharge(ped_handle, 1.0);
            }
        }
    }

    fn tick(&mut self, g: &Game<'_>) {
        if !self.enabled {
            return;
        }
        self.apply_once(g, false, false);
    }

    fn save(&self, g: &Game<'_>) {
        let store = g.store();
        let _ = store.set("no_hunger.enabled", self.enabled);
    }

    fn load(&mut self, g: &Game<'_>) {
        let store = g.store();
        self.enabled = store.get_bool("no_hunger.enabled").unwrap_or(true);
    }
}

struct NoHungerMenu {
    state: Rc<RefCell<State>>,
}

impl NoHungerMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let mut st = self.state.borrow_mut();
        st.natives.ensure();
        let stam_str = g
            .player()
            .ok()
            .and_then(|p| p.entity().handle().ok())
            .and_then(|h| {
                let cur = st.natives.get_stamina(h)?;
                let max = st.natives.get_max_stamina(h).unwrap_or(100.0);
                Some(format!("{:.0}/{:.0}", cur, max))
            })
            .unwrap_or_else(|| format!("--"));

        let status = if st.enabled { "ACTIVE" } else { "OFF" };

        let rows = alloc::vec![
            Row::toggle("No Hunger", st.enabled)
                .detail(stam_str)
                .description("Clears hunger, fatigue, overfed & sickness and keeps stamina & regen full"),
            Row::action("Instant Full Refill")
                .description("Immediately clears hunger/fatigue/sickness and refills stamina & health"),
        ];

        Page::new(PAGE_MAIN, format!("No Hunger Mod ({status})"), rows)
    }

    fn refresh(&self, g: &Game<'_>, menu: &mut Menu) {
        let page = self.build_main(g);
        if let Some(p) = menu.page_mut() {
            p.title = page.title;
            p.set_rows(page.rows);
        }
    }
}

impl MenuHandler for NoHungerMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_ENABLED,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.enabled = on;
                    st.save(g);
                    if on {
                        st.apply_once(g, false, true);
                    } else {
                        st.restore_vanilla_multipliers(g);
                    }
                }
                let _ = g.notify(if on {
                    "No Hunger: ON"
                } else {
                    "No Hunger: OFF (vanilla decay restored)"
                });
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_REFILL_NOW,
            } => {
                self.state.borrow_mut().apply_once(g, true, true);
                let _ = g.notify("Hunger cleared & stamina/health refilled!");
                self.refresh(g, menu);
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
        {
            let mut st = s_start.borrow_mut();
            st.load(g);
            st.natives.ensure();
            viper::log!("no-hunger v0.2.1 ready (enabled={})", st.enabled);
            if st.enabled {
                st.apply_once(g, false, true);
            }
        }
        let s_tick = Rc::clone(&s_start);
        g.every(250, move |g| {
            s_tick.borrow_mut().tick(g);
            Ok(Flow::Continue)
        });
        Ok(())
    });

    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        s_unload.borrow_mut().restore_vanilla_multipliers(g);
        Ok(())
    });

    let s_toggle = Rc::clone(&state);
    m.unbound_action("toggle_no_hunger", move |g| {
        let on = {
            let mut st = s_toggle.borrow_mut();
            st.enabled = !st.enabled;
            st.save(g);
            if st.enabled {
                st.apply_once(g, false, true);
            } else {
                st.restore_vanilla_multipliers(g);
            }
            st.enabled
        };
        let _ = g.notify(if on {
            "No Hunger Mod: ON"
        } else {
            "No Hunger Mod: OFF"
        });
        Ok(())
    });

    let s_refill = Rc::clone(&state);
    m.unbound_action("refill_hunger_stamina", move |g| {
        s_refill.borrow_mut().apply_once(g, true, true);
        let _ = g.notify("Hunger, Nutrition & Stamina refilled!");
        Ok(())
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F10, NoHungerMenu { state: s_menu });
}
