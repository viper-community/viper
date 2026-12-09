//! Crime Syndicate (`viper_crime_syndicate` v0.1.0) for GTA VI (VIper).
//!
//! Run a gang from the mod menu. What is real in the game and what is bookkeeping:
//!
//! In the world (real peds, real AI tasks):
//! - Scan (`Alt+O`) reads the living human NPCs within 12 m (cops, security, the partner and
//!   your own crew are skipped) and gives each one a fixed dossier from its model and handle:
//!   `Willing Soldier`, `Elite Soldier` (150 Rep), `Operations Manager` (250 Rep) or
//!   `Uninterested`, with combat/stealth/driving stats and the cut they want.
//! - Recruiting a soldier (`Alt+O` twice on the same NPC, or the Scan & Recruit page) puts that
//!   very NPC in your relationship group, arms it, gives it a green blip and makes it follow you
//!   in a squad (if a backup slot is free).
//! - Call Backup (`Alt+I`) spawns up to 3 Available soldiers (their own model when it is loaded,
//!   else a human model already streamed nearby) as armed followers. The squad runs after you
//!   in a wedge, fights back when you get hurt (Reinforcements stance) or only follows (Hang Out
//!   stance), and tries to get into your car as passengers. 3 is the cap so a 5-seat car still
//!   has room for you and your partner. `Alt+U` sends them home.
//! - A crew member who dies as backup is KIA and leaves the roster.
//! - Every soldier has their own page (roster): call just them, send them home, pay their bail
//!   or cut them loose.
//!
//! Off screen (timed jobs, no peds involved):
//! - Squad missions (Gang Base Raid, Jewelry Heist, Armored Convoy Hit, VIP Ransom Op) send 1-5
//!   soldiers away for a while; the outcome is rolled from their stats, the Lethality and Fence
//!   settings. Success pays real cash into your wallet (minus the crew's cut) and Rep. Failure
//!   gets soldiers jailed (bail is paid from your real cash) or killed.
//! - Operations Managers run one kind of job on their own with your idle soldiers.
//! - Lethality and kidnapping (VIP Ransom) move your Alignment toward Ruthless; Non-Lethal moves
//!   it toward Professional.
//! - The Ops Log is the crew group chat: every dispatch, payout, bail and loss.
//!
//! Not in this version: gang territories and occupying raided bases (no framework access to
//! the game's gang-territory or base state yet), real on-map missions, and texting crew from
//! the in-game phone (crew are "messaged" from their roster page instead).
#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::query::Hits;
use viper::{
    Blip, BlipType, Formation, Gait, Game, Item, Model, Ped, RelationshipGroup, Result,
    ScriptHandle, TaskId, Vec3, Weapon,
};
#[cfg(not(test))]
use viper::{Chord, Key, Mod};
use viper_rt::command::Args;
use viper_rt::config::Config;
use viper_rt::engine;
#[cfg(not(test))]
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.1.1";
const DEFAULT_KEY_SYNDICATE_SCAN: &str = "Alt+O";
const DEFAULT_KEY_SYNDICATE_BACKUP: &str = "Alt+I";
const DEFAULT_KEY_SYNDICATE_DISMISS: &str = "Alt+U";

// Store keys (`g.store()`).
const STORE_REP: &str = "syndicate.rep";
const STORE_ALIGNMENT: &str = "syndicate.alignment";
const STORE_LETHALITY: &str = "syndicate.lethality";
const STORE_FENCE: &str = "syndicate.fence";
const STORE_NEXT_ID: &str = "syndicate.next_id";
const STORE_TOTAL_EARNED: &str = "syndicate.total_earned";
const STORE_TOTAL_OPS: &str = "syndicate.total_ops";
const STORE_SOLDIERS: &str = "syndicate.soldiers";
const STORE_MANAGERS: &str = "syndicate.managers";
const STORE_OPS_LOG: &str = "syndicate.ops_log";

// Gameplay constants.
const SCAN_RADIUS_M: f32 = 12.0;
const QUICK_RECRUIT_WINDOW_MS: u64 = 15_000;
const TICK_INTERVAL_MS: u64 = 1_000;
const MENU_REFRESH_MS: u64 = 500;
const MANAGER_COOLDOWN_MS: u64 = 45_000;
const MAX_SQUAD_DISPATCH: usize = 5;
/// Up to 3 so a 5-seat car still fits the player, the partner and the crew.
const MAX_STREET_BACKUP: usize = 3;
const MAX_OPS_LOG: usize = 20;
const BACKUP_SPACING_M: f32 = 2.0;
const BACKUP_DEFEND_RADIUS_M: f32 = 40.0;
const BACKUP_AMMO: u32 = 300;

// Rep thresholds.
const REP_ELITE_SOLDIER: u32 = 150;
const REP_MANAGER_UNLOCK: u32 = 250;
/// Rep at which every crew/manager cap tier is unlocked (see `max_soldiers_for_rep`).
const REP_MAX_TIER: u32 = 800;

// Menu page IDs.
const PAGE_MAIN: u32 = 0;
const PAGE_PROSPECTS: u32 = 1;
const PAGE_DISPATCH: u32 = 2;
const PAGE_ROSTER: u32 = 3;
const PAGE_MANAGERS: u32 = 4;
const PAGE_OPS_LOG: u32 = 5;
const PAGE_SOLDIER: u32 = 6;
const PAGE_DEBUG: u32 = 7;

// Main page row indices.
const ROW_MAIN_STATUS: usize = 0;
const ROW_MAIN_SCAN: usize = 1;
const ROW_MAIN_PROSPECTS: usize = 2;
const ROW_MAIN_DISPATCH: usize = 3;
const ROW_MAIN_ROSTER: usize = 4;
const ROW_MAIN_MANAGERS: usize = 5;
const ROW_MAIN_BACKUP_CALL: usize = 6;
const ROW_MAIN_BACKUP_DISMISS: usize = 7;
const ROW_MAIN_STANCE: usize = 8;
const ROW_MAIN_LETHALITY: usize = 9;
const ROW_MAIN_FENCE: usize = 10;
const ROW_MAIN_OPS_LOG: usize = 11;
const ROW_MAIN_DEBUG: usize = 12;

// Debug page rows.
const ROW_DBG_REP_50: usize = 0;
const ROW_DBG_REP_250: usize = 1;
const ROW_DBG_REP_1000: usize = 2;
const ROW_DBG_REP_ZERO: usize = 3;
const ROW_DBG_UNLOCK_TIERS: usize = 4;
const ROW_DBG_FINISH_JOBS: usize = 5;
const ROW_DBG_RELEASE_JAILED: usize = 6;

// Soldier page row indices.
const ROW_SOL_INFO: usize = 0;
const ROW_SOL_CALL: usize = 1;
const ROW_SOL_SEND_HOME: usize = 2;
const ROW_SOL_BAIL: usize = 3;
const ROW_SOL_REMOVE: usize = 4;

// Dispatch page row indices.
const ROW_DISP_MISSION: usize = 0;
const ROW_DISP_TARGET: usize = 1;
const ROW_DISP_SIZE: usize = 2;
const ROW_DISP_PREVIEW: usize = 3;
const ROW_DISP_LAUNCH: usize = 4;

// Verified GTA VI 1.0.2.1 protagonist model hashes.
const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

// Verified GTA VI 1.0.2.1 script native hashes.
const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;
const NATIVE_IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;

/// Verified GTA VI 1.0.2.1 law enforcement & security human ped model hashes (skipped during scan).
const LEO_SECURITY_MODEL_HASHES: &[u64] = &[
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
    0x1790_F600_F07B_321B, // s_f_m_dirtycops_00
    0xDFD6_736E_AE43_BE37, // cs_dirtycop_01
    0x1BEA_588A_CACF_75AD, // cs_dirtycop_02
    0xCE2C_08B1_3D84_309F, // cs_parole_officer
    0xE309_3586_4A8F_DB5A, // s_m_x_aa_armoredswat_00
    0x7836_2824_84C6_4B0B, // s_m_x_aa_coastguardtacticallight_00
    0xEE73_56B2_4682_FB94, // s_m_x_aa_elitecoastguard_00
    0x7C16_0984_8CA4_9D85, // s_m_x_aa_coastguard_00
    0x12CD_96FF_8452_592A, // s_f_x_aa_coastguard_00
    0x3FDC_A8BF_D9F8_00AE, // s_m_x_aa_navycombat_00
    0xA562_4D7F_943B_F2D0, // s_m_x_aa_parkranger_00
    0x9B6F_2398_3ACB_EF8A, // s_f_x_aa_parkranger_00
    0x578E_3969_C3F1_BC3A, // s_m_x_aa_securityguardprison_00
    0x397A_DC12_AC14_EEE3, // s_f_m_prison_guard_00
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
];

/// Verified GTA VI 1.0.2.1 human fallback models for street backup spawns.
const VERIFIED_HUMAN_FALLBACK_MODELS: &[u64] = &[
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
];

const SOLDIER_NAMES: &[&str] = &[
    "Dante", "Rico", "Sable", "Kilo", "Vega", "Mako", "Nyx", "Cobra", "Toro", "Jinx", "Rook",
    "Zara", "Blade", "Echo", "Sloan", "Bane", "Haze", "Knox", "Mina", "Cruz", "Fury", "Onyx",
    "Raze", "Vera",
];

const MANAGER_NAMES: &[&str] = &[
    "Vance", "Marlowe", "Delgado", "Sterling", "Serrano", "Duval", "Castellano", "Mercer",
];

// -------------------------------------------------------------------------------------------------
// Pure-Rust Domain Logic (100% Host Unit-Testable)
// -------------------------------------------------------------------------------------------------

/// Deterministic 64-bit splitmix64 mixer.
fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn is_leo_or_security_model(model_hash: u64) -> bool {
    LEO_SECURITY_MODEL_HASHES.contains(&model_hash)
}

/// Max soldiers scales with Reputation: 4 at 0 Rep -> up to 12 at 800+ Rep.
fn max_soldiers_for_rep(rep: u32) -> usize {
    if rep >= 800 {
        12
    } else if rep >= 500 {
        10
    } else if rep >= 250 {
        8
    } else if rep >= 100 {
        6
    } else {
        4
    }
}

/// Max Operations Managers scales with Reputation: 0 (<250), 1 (250+), 2 (500+), 3 (800+).
fn max_managers_for_rep(rep: u32) -> usize {
    if rep >= 800 {
        3
    } else if rep >= 500 {
        2
    } else if rep >= REP_MANAGER_UNLOCK {
        1
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Disposition {
    WillingSoldier,
    EliteSoldier,
    OperationsManager,
    Uninterested,
}

impl Disposition {
    fn label(self) -> &'static str {
        match self {
            Self::WillingSoldier => "Willing Soldier",
            Self::EliteSoldier => "Elite Soldier",
            Self::OperationsManager => "Operations Manager",
            Self::Uninterested => "Uninterested",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ProspectProfile {
    codename: String,
    disposition: Disposition,
    combat: u8,
    stealth: u8,
    driving: u8,
    cut_pct: u8,
    model_hash: u64,
}

/// Deterministically rolls an NPC's syndicate disposition and stats from their model hash + salt.
fn roll_npc_prospect(model_hash: u64, entity_salt: u64, in_interior: bool) -> ProspectProfile {
    let h1 = mix64(model_hash ^ entity_salt.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let h2 = mix64(h1 ^ 0x517C_C1B7_2722_0A95);
    let h3 = mix64(h2.wrapping_add(0xD6E8_FEB8_6659_FD93));

    let mut bucket = (h1 % 100) as u32;
    // Slight interior/suit bias for Operations Managers.
    if in_interior && bucket >= 75 && bucket < 85 {
        bucket = 68;
    }

    let disposition = if bucket < 44 {
        Disposition::WillingSoldier
    } else if bucket < 62 {
        Disposition::EliteSoldier
    } else if bucket < 76 {
        Disposition::OperationsManager
    } else {
        Disposition::Uninterested
    };

    let (combat, stealth, driving, cut_pct, codename) = match disposition {
        Disposition::WillingSoldier => {
            let c = 3 + ((h2 & 0xFF) as u8 % 6); // 3..=8
            let s = 2 + (((h2 >> 8) & 0xFF) as u8 % 7); // 2..=8
            let d = 2 + (((h2 >> 16) & 0xFF) as u8 % 7); // 2..=8
            let cut = 10 + (((h3 & 0xFF) as u8) % 11); // 10..=20%
            let base = SOLDIER_NAMES[(h3 >> 16) as usize % SOLDIER_NAMES.len()];
            let tag = ((h3 >> 32) % 90 + 10) as u32;
            (c, s, d, cut, format!("{base}-{tag}"))
        }
        Disposition::EliteSoldier => {
            let c = 7 + ((h2 & 0xFF) as u8 % 4); // 7..=10
            let s = 6 + (((h2 >> 8) & 0xFF) as u8 % 5); // 6..=10
            let d = 6 + (((h2 >> 16) & 0xFF) as u8 % 5); // 6..=10
            let cut = 18 + (((h3 & 0xFF) as u8) % 10); // 18..=27%
            let base = SOLDIER_NAMES[(h3 >> 16) as usize % SOLDIER_NAMES.len()];
            let tag = ((h3 >> 32) % 90 + 10) as u32;
            (c, s, d, cut, format!("Elite {base}-{tag}"))
        }
        Disposition::OperationsManager => {
            let c = 4 + ((h2 & 0xFF) as u8 % 5); // 4..=8
            let s = 6 + (((h2 >> 8) & 0xFF) as u8 % 5); // 6..=10
            let d = 5 + (((h2 >> 16) & 0xFF) as u8 % 5); // 5..=9
            let cut = 10 + (((h3 & 0xFF) as u8) % 9); // 10..=18%
            let base = MANAGER_NAMES[(h3 >> 16) as usize % MANAGER_NAMES.len()];
            let tag = ((h3 >> 32) % 90 + 10) as u32;
            (c, s, d, cut, format!("Mgr {base}-{tag}"))
        }
        Disposition::Uninterested => {
            let c = 1 + ((h2 & 0xFF) as u8 % 5);
            let s = 1 + (((h2 >> 8) & 0xFF) as u8 % 5);
            let d = 1 + (((h2 >> 16) & 0xFF) as u8 % 5);
            let base = SOLDIER_NAMES[(h3 >> 16) as usize % SOLDIER_NAMES.len()];
            (c, s, d, 0, String::from(base))
        }
    };

    ProspectProfile {
        codename,
        disposition,
        combat: combat.clamp(1, 10),
        stealth: stealth.clamp(1, 10),
        driving: driving.clamp(1, 10),
        cut_pct,
        model_hash,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecruitBlocked {
    Uninterested,
    NeedsRep(u32),
    SoldierRosterFull(usize),
    ManagerRosterFull(usize),
}

fn check_can_recruit(
    disposition: Disposition,
    rep: u32,
    current_soldiers: usize,
    current_managers: usize,
) -> core::result::Result<(), RecruitBlocked> {
    match disposition {
        Disposition::Uninterested => Err(RecruitBlocked::Uninterested),
        Disposition::WillingSoldier => {
            let cap = max_soldiers_for_rep(rep);
            if current_soldiers >= cap {
                Err(RecruitBlocked::SoldierRosterFull(cap))
            } else {
                Ok(())
            }
        }
        Disposition::EliteSoldier => {
            if rep < REP_ELITE_SOLDIER {
                return Err(RecruitBlocked::NeedsRep(REP_ELITE_SOLDIER));
            }
            let cap = max_soldiers_for_rep(rep);
            if current_soldiers >= cap {
                Err(RecruitBlocked::SoldierRosterFull(cap))
            } else {
                Ok(())
            }
        }
        Disposition::OperationsManager => {
            if rep < REP_MANAGER_UNLOCK {
                return Err(RecruitBlocked::NeedsRep(REP_MANAGER_UNLOCK));
            }
            let cap = max_managers_for_rep(rep);
            if current_managers >= cap {
                Err(RecruitBlocked::ManagerRosterFull(cap))
            } else {
                Ok(())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LethalityDirective {
    LowNonLethal,
    Balanced,
    HighLethality,
}

impl LethalityDirective {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::LowNonLethal,
            2 => Self::HighLethality,
            _ => Self::Balanced,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::LowNonLethal => 0,
            Self::Balanced => 1,
            Self::HighLethality => 2,
        }
    }

    fn cycle(self) -> Self {
        match self {
            Self::LowNonLethal => Self::Balanced,
            Self::Balanced => Self::HighLethality,
            Self::HighLethality => Self::LowNonLethal,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::LowNonLethal => "Low / Non-Lethal",
            Self::Balanced => "Balanced",
            Self::HighLethality => "High Lethality",
        }
    }

    /// Success chance bonus/penalty in percentage points.
    fn success_mod(self) -> i32 {
        match self {
            Self::LowNonLethal => -4,
            Self::Balanced => 0,
            Self::HighLethality => 6,
        }
    }

    /// Alignment shift per completed op (`-100` Professional <-> `+100` Ruthless).
    fn alignment_shift(self) -> i32 {
        match self {
            Self::LowNonLethal => -8,
            Self::Balanced => 0,
            Self::HighLethality => 10,
        }
    }

    /// On mission failure, chance (0..100) that a caught soldier is KIA instead of Imprisoned.
    fn failure_kia_pct(self) -> u8 {
        match self {
            Self::LowNonLethal => 10,
            Self::Balanced => 28,
            Self::HighLethality => 55,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FenceDirective {
    StreetFence,
    BlackMarketBroker,
    HighEndCollector,
}

impl FenceDirective {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::StreetFence,
            2 => Self::HighEndCollector,
            _ => Self::BlackMarketBroker,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::StreetFence => 0,
            Self::BlackMarketBroker => 1,
            Self::HighEndCollector => 2,
        }
    }

    fn cycle(self) -> Self {
        match self {
            Self::StreetFence => Self::BlackMarketBroker,
            Self::BlackMarketBroker => Self::HighEndCollector,
            Self::HighEndCollector => Self::StreetFence,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::StreetFence => "Street Fence (80% Fast)",
            Self::BlackMarketBroker => "Black Market Broker (100%)",
            Self::HighEndCollector => "High-End Collector (125% Jewels)",
        }
    }

    /// Payout multiplier percentage for a given mission kind.
    fn payout_pct(self, kind: MissionKind) -> u32 {
        match self {
            Self::StreetFence => 80,
            Self::BlackMarketBroker => 100,
            Self::HighEndCollector => match kind {
                MissionKind::JewelryHeist | MissionKind::VipRansomOp => 125,
                MissionKind::GangBaseRaid | MissionKind::ArmoredConvoyHit => 110,
            },
        }
    }

    /// Success modifier (Street Fence is safer/faster; Collector adds sting/heat risk).
    fn success_mod(self) -> i32 {
        match self {
            Self::StreetFence => 8,
            Self::BlackMarketBroker => 0,
            Self::HighEndCollector => -10,
        }
    }
}

fn apply_alignment_shift(current: i32, delta: i32) -> i32 {
    current.saturating_add(delta).clamp(-100, 100)
}

fn alignment_label(alignment: i32) -> &'static str {
    if alignment <= -60 {
        "Ghost Professional"
    } else if alignment <= -20 {
        "Professional"
    } else if alignment < 20 {
        "Pragmatic"
    } else if alignment < 60 {
        "Ruthless"
    } else {
        "Apex Warlord"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MissionKind {
    GangBaseRaid,
    JewelryHeist,
    ArmoredConvoyHit,
    VipRansomOp,
}

impl MissionKind {
    fn cycle(self) -> Self {
        match self {
            Self::GangBaseRaid => Self::JewelryHeist,
            Self::JewelryHeist => Self::ArmoredConvoyHit,
            Self::ArmoredConvoyHit => Self::VipRansomOp,
            Self::VipRansomOp => Self::GangBaseRaid,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::GangBaseRaid => "Gang Base Raid",
            Self::JewelryHeist => "Jewelry Heist",
            Self::ArmoredConvoyHit => "Armored Convoy Hit",
            Self::VipRansomOp => "VIP Ransom Op",
        }
    }

    fn loot_label(self) -> &'static str {
        match self {
            Self::GangBaseRaid => "Cash & Weapons",
            Self::JewelryHeist => "High-Value Jewelry",
            Self::ArmoredConvoyHit => "Armored Cash Score",
            Self::VipRansomOp => "VIP Ransom & Valuables",
        }
    }

    fn base_payout_range(self) -> (u32, u32) {
        match self {
            Self::GangBaseRaid => (6_000, 14_000),
            Self::JewelryHeist => (9_000, 20_000),
            Self::ArmoredConvoyHit => (12_000, 26_000),
            Self::VipRansomOp => (10_000, 22_000),
        }
    }

    fn rep_reward(self) -> u32 {
        match self {
            Self::GangBaseRaid => 35,
            Self::JewelryHeist => 45,
            Self::ArmoredConvoyHit => 55,
            Self::VipRansomOp => 50,
        }
    }

    /// Extra Alignment shift for the nature of the job (kidnapping is Ruthless work).
    fn alignment_extra(self) -> i32 {
        match self {
            Self::VipRansomOp => 6,
            _ => 0,
        }
    }

    fn duration_ms(self) -> u64 {
        match self {
            Self::GangBaseRaid => 25_000,
            Self::JewelryHeist => 32_000,
            Self::ArmoredConvoyHit => 38_000,
            Self::VipRansomOp => 35_000,
        }
    }

    /// Difficulty rating (higher = needs stronger/larger squad).
    fn difficulty(self) -> i32 {
        match self {
            Self::GangBaseRaid => 26,
            Self::JewelryHeist => 30,
            Self::ArmoredConvoyHit => 36,
            Self::VipRansomOp => 32,
        }
    }

    /// Weighted stat contribution for one soldier on this mission.
    fn soldier_score(self, s: &Soldier) -> i32 {
        let (c, st, d) = (s.combat as i32, s.stealth as i32, s.driving as i32);
        match self {
            Self::GangBaseRaid => (c * 3 + d + st) / 2,
            Self::JewelryHeist => (st * 2 + d * 2 + c) / 2,
            Self::ArmoredConvoyHit => (c * 2 + d * 2 + st) / 2,
            Self::VipRansomOp => (st * 2 + c * 2 + d) / 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MissionTarget {
    MapWaypoint,
    ViceBeachStrip,
    PortGellhorn,
    StarfishIsland,
    LeonidaKeys,
    LittleCubaWarehouse,
}

impl MissionTarget {
    fn cycle(self) -> Self {
        match self {
            Self::MapWaypoint => Self::ViceBeachStrip,
            Self::ViceBeachStrip => Self::PortGellhorn,
            Self::PortGellhorn => Self::StarfishIsland,
            Self::StarfishIsland => Self::LeonidaKeys,
            Self::LeonidaKeys => Self::LittleCubaWarehouse,
            Self::LittleCubaWarehouse => Self::MapWaypoint,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::MapWaypoint => "Map Waypoint",
            Self::ViceBeachStrip => "Vice Beach Strip",
            Self::PortGellhorn => "Port Gellhorn Docks",
            Self::StarfishIsland => "Starfish Island Estates",
            Self::LeonidaKeys => "Leonida Keys Highway",
            Self::LittleCubaWarehouse => "Little Cuba Warehouse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SoldierStatus {
    Available,
    OnMission { return_at_ms: u64 },
    StreetBackup,
    Imprisoned { bail_cost: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Soldier {
    id: u32,
    codename: String,
    elite: bool,
    combat: u8,
    stealth: u8,
    driving: u8,
    cut_pct: u8,
    model_hash: u64,
    missions_done: u16,
    status: SoldierStatus,
}

impl Soldier {
    fn bail_cost_estimate(&self) -> u32 {
        let stat_sum = (self.combat as u32) + (self.stealth as u32) + (self.driving as u32);
        let base = if self.elite { 3_500 } else { 1_800 };
        base + stat_sum * 120
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManagerOrder {
    Idle,
    AutoGangRaids,
    AutoJewelryHeists,
    AutoRansomOps,
}

impl ManagerOrder {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::AutoGangRaids,
            2 => Self::AutoJewelryHeists,
            3 => Self::AutoRansomOps,
            _ => Self::Idle,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::AutoGangRaids => 1,
            Self::AutoJewelryHeists => 2,
            Self::AutoRansomOps => 3,
        }
    }

    fn cycle(self) -> Self {
        match self {
            Self::Idle => Self::AutoGangRaids,
            Self::AutoGangRaids => Self::AutoJewelryHeists,
            Self::AutoJewelryHeists => Self::AutoRansomOps,
            Self::AutoRansomOps => Self::Idle,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::AutoGangRaids => "Auto Gang Raids",
            Self::AutoJewelryHeists => "Auto Jewelry Heists",
            Self::AutoRansomOps => "Auto Ransom Ops",
        }
    }

    fn mission_kind(self) -> Option<MissionKind> {
        match self {
            Self::Idle => None,
            Self::AutoGangRaids => Some(MissionKind::GangBaseRaid),
            Self::AutoJewelryHeists => Some(MissionKind::JewelryHeist),
            Self::AutoRansomOps => Some(MissionKind::VipRansomOp),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OperationsManager {
    id: u32,
    codename: String,
    cut_pct: u8,
    order: ManagerOrder,
    last_dispatch_ms: u64,
    ops_managed: u16,
}

/// Computes squad success probability (15..=95%) for a mission given soldiers and directives.
fn compute_success_chance_pct(
    kind: MissionKind,
    squad: &[&Soldier],
    lethality: LethalityDirective,
    fence: FenceDirective,
) -> u8 {
    if squad.is_empty() {
        return 0;
    }
    let total_power: i32 = squad.iter().map(|s| kind.soldier_score(s)).sum();
    // Base 52% + 2% per point above difficulty (or -2% below), plus directive modifiers.
    let diff_delta = (total_power - kind.difficulty()) * 2;
    let raw = 52 + diff_delta + lethality.success_mod() + fence.success_mod();
    raw.clamp(15, 95) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CasualtyKind {
    Imprisoned { bail_cost: u32 },
    Kia,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct MissionResolution {
    succeeded: bool,
    success_chance_pct: u8,
    gross_loot: u32,
    fenced_gross: u32,
    total_cut_pct: u8,
    crew_cut: u32,
    net_payout: u32,
    rep_delta: u32,
    alignment_delta: i32,
    casualties: Vec<(u32, CasualtyKind)>,
}

/// Resolves a completed squad mission deterministically from `roll_seed`.
fn resolve_squad_mission(
    kind: MissionKind,
    squad: &[&Soldier],
    lethality: LethalityDirective,
    fence: FenceDirective,
    manager_cut_pct: u8,
    roll_seed: u64,
) -> MissionResolution {
    let chance = compute_success_chance_pct(kind, squad, lethality, fence);
    let h1 = mix64(roll_seed ^ 0xA1B2_C3D4_E5F6_0718);
    let h2 = mix64(h1.wrapping_add(0x9E37_79B9_7F4A_7C15));

    let roll = (h1 % 100) as u8;
    let succeeded = roll < chance;
    // Kidnapping (VIP Ransom) always leans Ruthless on top of the lethality setting.
    let alignment_delta = lethality.alignment_shift() + kind.alignment_extra();

    if succeeded {
        let (min_pay, max_pay) = kind.base_payout_range();
        let span = max_pay.saturating_sub(min_pay).max(1);
        let squad_bonus_pct = (squad.len().min(MAX_SQUAD_DISPATCH) as u32) * 8; // +8% per soldier
        let raw_loot = min_pay + ((h2 as u32) % (span + 1));
        let gross_loot = raw_loot.saturating_mul(100 + squad_bonus_pct) / 100;

        let fence_mult = fence.payout_pct(kind);
        let fenced_gross = gross_loot.saturating_mul(fence_mult) / 100;

        // Sum soldier cuts + manager half-cut, capped at 75% so boss always keeps >= 25%.
        let soldier_cut_sum: u32 = squad.iter().map(|s| s.cut_pct as u32).sum();
        let total_cut_pct = (soldier_cut_sum + (manager_cut_pct as u32 / 2)).min(75) as u8;
        let crew_cut = fenced_gross.saturating_mul(total_cut_pct as u32) / 100;
        let net_payout = fenced_gross.saturating_sub(crew_cut).max(100);

        MissionResolution {
            succeeded: true,
            success_chance_pct: chance,
            gross_loot,
            fenced_gross,
            total_cut_pct,
            crew_cut,
            net_payout,
            rep_delta: kind.rep_reward(),
            alignment_delta,
            casualties: Vec::new(),
        }
    } else {
        // Failure consequences: at least 1 soldier gets Imprisoned or KIA; others may also be hit.
        let kia_pct = lethality.failure_kia_pct();
        let mut casualties = Vec::new();
        for (idx, s) in squad.iter().enumerate() {
            let sh = mix64(h2 ^ ((s.id as u64).wrapping_mul(0x1337_CAFE)) ^ (idx as u64));
            let hit = idx == 0 || (sh % 100) < 35;
            if hit {
                let kind_roll = ((sh >> 16) % 100) as u8;
                if kind_roll < kia_pct {
                    casualties.push((s.id, CasualtyKind::Kia));
                } else {
                    casualties.push((
                        s.id,
                        CasualtyKind::Imprisoned {
                            bail_cost: s.bail_cost_estimate(),
                        },
                    ));
                }
            }
        }
        MissionResolution {
            succeeded: false,
            success_chance_pct: chance,
            gross_loot: 0,
            fenced_gross: 0,
            total_cut_pct: 0,
            crew_cut: 0,
            net_payout: 0,
            rep_delta: 0,
            alignment_delta,
            casualties,
        }
    }
}

/// Plans an autonomous dispatch for one Operations Manager if their cooldown has elapsed
/// and at least 1 idle (`Available`) soldier is ready.
fn plan_manager_dispatch(
    mgr: &OperationsManager,
    soldiers: &[Soldier],
    now_ms: u64,
) -> Option<(MissionKind, Vec<u32>)> {
    let kind = mgr.order.mission_kind()?;
    if mgr.last_dispatch_ms != 0 && now_ms.saturating_sub(mgr.last_dispatch_ms) < MANAGER_COOLDOWN_MS
    {
        return None;
    }
    let mut chosen: Vec<u32> = Vec::new();
    for s in soldiers {
        if matches!(s.status, SoldierStatus::Available) {
            chosen.push(s.id);
            if chosen.len() >= 3 {
                break;
            }
        }
    }
    if chosen.is_empty() {
        None
    } else {
        Some((kind, chosen))
    }
}

// -------------------------------------------------------------------------------------------------
// Store Serialization (No Serde, Crash-Free Pipe Format)
// -------------------------------------------------------------------------------------------------

fn sanitize_field(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '|' | ';' | '\n' | '\r' | '\t' => ' ',
            _ => c,
        })
        .collect()
}

fn encode_soldiers(soldiers: &[Soldier]) -> String {
    let mut out = String::new();
    for (i, s) in soldiers.iter().enumerate() {
        if i > 0 {
            out.push(';');
        }
        let (st_code, st_val) = match s.status {
            SoldierStatus::Imprisoned { bail_cost } => (1u8, bail_cost),
            // Transient in-world / in-flight states reset to Available on fresh reload.
            SoldierStatus::Available
            | SoldierStatus::OnMission { .. }
            | SoldierStatus::StreetBackup => (0u8, 0u32),
        };
        out.push_str(&format!(
            "{}|{}|{}|{}|{}|{}|{}|{:x}|{}|{}|{}",
            s.id,
            sanitize_field(&s.codename),
            if s.elite { 1 } else { 0 },
            s.combat,
            s.stealth,
            s.driving,
            s.cut_pct,
            s.model_hash,
            s.missions_done,
            st_code,
            st_val
        ));
    }
    out
}

fn decode_soldiers(raw: &str) -> Vec<Soldier> {
    let mut out = Vec::new();
    for entry in raw.split(';') {
        if entry.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = entry.split('|').collect();
        if parts.len() < 11 {
            continue;
        }
        let Ok(id) = parts[0].parse::<u32>() else { continue };
        let codename = String::from(parts[1]);
        let elite = parts[2] == "1";
        let combat = parts[3].parse::<u8>().unwrap_or(5).clamp(1, 10);
        let stealth = parts[4].parse::<u8>().unwrap_or(5).clamp(1, 10);
        let driving = parts[5].parse::<u8>().unwrap_or(5).clamp(1, 10);
        let cut_pct = parts[6].parse::<u8>().unwrap_or(15).min(50);
        let model_hash = u64::from_str_radix(parts[7], 16).unwrap_or(0);
        let missions_done = parts[8].parse::<u16>().unwrap_or(0);
        let st_code = parts[9].parse::<u8>().unwrap_or(0);
        let st_val = parts[10].parse::<u32>().unwrap_or(2_500);
        let status = if st_code == 1 {
            SoldierStatus::Imprisoned { bail_cost: st_val }
        } else {
            SoldierStatus::Available
        };
        out.push(Soldier {
            id,
            codename,
            elite,
            combat,
            stealth,
            driving,
            cut_pct,
            model_hash,
            missions_done,
            status,
        });
    }
    out
}

fn encode_managers(managers: &[OperationsManager]) -> String {
    let mut out = String::new();
    for (i, m) in managers.iter().enumerate() {
        if i > 0 {
            out.push(';');
        }
        out.push_str(&format!(
            "{}|{}|{}|{}|{}",
            m.id,
            sanitize_field(&m.codename),
            m.cut_pct,
            m.order.to_u8(),
            m.ops_managed
        ));
    }
    out
}

fn decode_managers(raw: &str) -> Vec<OperationsManager> {
    let mut out = Vec::new();
    for entry in raw.split(';') {
        if entry.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = entry.split('|').collect();
        if parts.len() < 5 {
            continue;
        }
        let Ok(id) = parts[0].parse::<u32>() else { continue };
        let codename = String::from(parts[1]);
        let cut_pct = parts[2].parse::<u8>().unwrap_or(12).min(40);
        let order = ManagerOrder::from_u8(parts[3].parse::<u8>().unwrap_or(0));
        let ops_managed = parts[4].parse::<u16>().unwrap_or(0);
        out.push(OperationsManager {
            id,
            codename,
            cut_pct,
            order,
            last_dispatch_ms: 0,
            ops_managed,
        });
    }
    out
}

fn encode_ops_log(log: &[String]) -> String {
    let mut out = String::new();
    for (i, line) in log.iter().take(MAX_OPS_LOG).enumerate() {
        if i > 0 {
            out.push(';');
        }
        out.push_str(&sanitize_field(line));
    }
    out
}

fn decode_ops_log(raw: &str) -> Vec<String> {
    raw.split(';')
        .filter(|s| !s.trim().is_empty())
        .take(MAX_OPS_LOG)
        .map(String::from)
        .collect()
}

// -------------------------------------------------------------------------------------------------
// TOML Keybind Seeding (`mods/viper_crime_syndicate.toml`)
// -------------------------------------------------------------------------------------------------

/// Seeds the default `[keys]` bindings that are missing. Never overwrites existing user bindings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;
    for (key, default) in [
        ("keys.syndicate_scan", DEFAULT_KEY_SYNDICATE_SCAN),
        ("keys.syndicate_backup", DEFAULT_KEY_SYNDICATE_BACKUP),
        ("keys.syndicate_dismiss", DEFAULT_KEY_SYNDICATE_DISMISS),
    ] {
        if cfg.get(key).is_none() {
            cfg.set(key, default);
            changed = true;
        }
    }
    changed.then(|| cfg.to_toml())
}

#[cfg(not(test))]
fn parent_wide_dir(dir: &[u16]) -> Option<Vec<u16>> {
    let mut len = dir.len();
    while len > 0 && (dir[len - 1] == b'\\' as u16 || dir[len - 1] == b'/' as u16) {
        len -= 1;
    }
    if len == 0 {
        return None;
    }
    let cut = dir[..len]
        .iter()
        .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)?;
    Some(dir[..=cut].to_vec())
}

#[cfg(not(test))]
fn seed_keybindings_in_dir(base_dir: &[u16]) {
    if base_dir.is_empty() {
        return;
    }
    let mods_dir = sys::WidePath::join(&[base_dir], "mods");
    if sys::file_attributes(&mods_dir).is_none() {
        return;
    }
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_crime_syndicate.toml");
    let existing = sys::read_file(&toml_path, 64 * 1024)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    if let Some(updated) = seed_missing_keybindings_toml(&existing) {
        let _ = sys::write_file_atomic(&toml_path, updated.as_bytes());
    }
}

#[cfg(not(test))]
fn ensure_launcher_keybindings_seeded() {
    let dir = sys::exe_dir();
    if dir.is_empty() {
        return;
    }
    seed_keybindings_in_dir(&dir);
    if let Some(parent) = parent_wide_dir(&dir) {
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_crime_syndicate.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Runtime State
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct ScannedProspect {
    handle: ScriptHandle,
    distance_m: u32,
    profile: ProspectProfile,
}

#[derive(Clone, Debug)]
struct ActiveMission {
    kind: MissionKind,
    target_label: String,
    soldier_ids: Vec<u32>,
    manager_id: Option<u32>,
    manager_cut_pct: u8,
    lethality: LethalityDirective,
    fence: FenceDirective,
    started_ms: u64,
    complete_at_ms: u64,
}

struct ActiveBackupMember {
    soldier_id: u32,
    handle: ScriptHandle,
    blip: Option<Blip>,
}

struct ModState {
    rep: u32,
    alignment: i32,
    lethality: LethalityDirective,
    fence: FenceDirective,
    next_id: u32,
    total_earned: u64,
    total_ops: u32,
    soldiers: Vec<Soldier>,
    managers: Vec<OperationsManager>,
    ops_log: Vec<String>,

    // Runtime-only state.
    scanned: Vec<ScannedProspect>,
    last_quick_scan_handle: Option<ScriptHandle>,
    last_quick_scan_ms: u64,
    active_missions: Vec<ActiveMission>,
    backup_members: Vec<ActiveBackupMember>,
    backup_squad_task: Option<TaskId>,
    tick_task: Option<TaskId>,

    // Settings (`[mod]`) and per-session choices.
    max_backup: usize,
    mission_time_pct: u32,
    hang_out: bool,
    selected_soldier: Option<u32>,

    // Dispatch submenu selections.
    selected_mission: MissionKind,
    selected_target: MissionTarget,
    selected_squad_size: usize,
    last_waypoint: Option<(f32, f32)>,
}

impl Default for ModState {
    fn default() -> Self {
        Self {
            rep: 0,
            alignment: 0,
            lethality: LethalityDirective::Balanced,
            fence: FenceDirective::BlackMarketBroker,
            next_id: 1,
            total_earned: 0,
            total_ops: 0,
            soldiers: Vec::new(),
            managers: Vec::new(),
            ops_log: Vec::new(),
            scanned: Vec::new(),
            last_quick_scan_handle: None,
            last_quick_scan_ms: 0,
            active_missions: Vec::new(),
            backup_members: Vec::new(),
            backup_squad_task: None,
            tick_task: None,
            max_backup: MAX_STREET_BACKUP,
            mission_time_pct: 100,
            hang_out: false,
            selected_soldier: None,
            selected_mission: MissionKind::GangBaseRaid,
            selected_target: MissionTarget::MapWaypoint,
            selected_squad_size: 2,
            last_waypoint: None,
        }
    }
}

impl ModState {
    fn push_log(&mut self, entry: String) {
        self.ops_log.insert(0, entry);
        if self.ops_log.len() > MAX_OPS_LOG {
            self.ops_log.truncate(MAX_OPS_LOG);
        }
    }

    fn mission_duration_ms(&self, kind: MissionKind) -> u64 {
        kind.duration_ms().saturating_mul(self.mission_time_pct as u64) / 100
    }

    fn available_soldier_count(&self) -> usize {
        self.soldiers
            .iter()
            .filter(|s| matches!(s.status, SoldierStatus::Available))
            .count()
    }
}

// -------------------------------------------------------------------------------------------------
// Verified GTA VI Native & World Helpers
// -------------------------------------------------------------------------------------------------

fn is_ped_human(g: &Game<'_>, ped: &Ped<'_>) -> bool {
    let Ok(h) = ped.handle() else {
        return false;
    };
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: verified GTA VI 1.0.2.1 native `(Handle) -> bool`.
    unsafe { g.call_by_hash(NATIVE_IS_PED_HUMAN, &a, 1) }
        .map(|r| r.bool())
        .unwrap_or(true)
}

fn secondary_player_ped_handle(g: &Game<'_>) -> Option<ScriptHandle> {
    let a = Args::new();
    // SAFETY: verified GTA VI 1.0.2.1 native `() -> Handle`.
    let h = unsafe { g.call_by_hash(NATIVE_VI_GET_SECONDARY_PLAYER_PED, &a, 1) }?.handle();
    if h.is_none() {
        None
    } else {
        Some(h)
    }
}

fn is_partner_ped(ped: &Ped<'_>, secondary_handle: Option<ScriptHandle>) -> bool {
    if let (Some(sh), Ok(ph)) = (secondary_handle, ped.handle()) {
        if ph == sh {
            return true;
        }
    }
    ped.model()
        .is_ok_and(|m| m == JASON_MODEL || m == LUCIA_MODEL)
}

fn is_ped_living(ped: &Ped<'_>) -> bool {
    ped.is_alive()
        && !ped.death_state().is_ok_and(|d| d.is_dead())
        && ped.health().is_ok_and(|hp| hp > 0)
}

fn resolve_ground_z(g: &Game<'_>, x: f32, y: f32, fallback_z: f32) -> f32 {
    if let Some(z) = engine::ground_z(Vec3::new(x, y, fallback_z + 40.0)) {
        return z + 0.4;
    }
    if let Ok(Some(hit)) = g.raycast(
        Vec3::new(x, y, fallback_z + 60.0),
        Vec3::new(x, y, fallback_z - 60.0),
        Hits::MAP,
        None,
    ) {
        return hit.position.z + 0.4;
    }
    if let Some(z) = engine::terrain_height(x, y) {
        return z + 0.4;
    }
    fallback_z
}

fn pick_backup_weapon(g: &Game<'_>, combat: u8) -> Option<Weapon> {
    let weapons = g.weapons();
    let preferred = if combat >= 8 {
        "rifle"
    } else if combat >= 5 {
        "smg"
    } else {
        "pistol"
    };
    let in_group = |group: &str, want: &str| group.to_ascii_lowercase().contains(want);
    weapons
        .iter()
        .find(|w| in_group(&w.group, preferred))
        .or_else(|| weapons.iter().find(|w| in_group(&w.group, "pistol")))
        .or_else(|| weapons.first())
        .map(|w| w.weapon)
}

fn pick_human_spawn_model(g: &Game<'_>, near: Vec3, preferred_hash: u64, idx: usize) -> Model {
    if preferred_hash != 0 && !is_leo_or_security_model(preferred_hash) {
        // Check if this model is already loaded on a nearby ped to avoid streaming stalls.
        for ped in g.peds_near(near, 90.0) {
            if let Ok(m) = ped.model() {
                if m.hash() == preferred_hash {
                    return m;
                }
            }
        }
    }
    let sec = secondary_player_ped_handle(g);
    let me_h = g.player().ok().and_then(|p| p.handle().ok());
    let mut loaded: Vec<Model> = Vec::new();
    for ped in g.peds_near(near, 90.0) {
        if me_h.is_some() && ped.handle().ok() == me_h {
            continue;
        }
        if is_partner_ped(&ped, sec) || !is_ped_human(g, &ped) {
            continue;
        }
        if let Ok(m) = ped.model() {
            if !loaded.contains(&m) {
                loaded.push(m);
            }
        }
        if loaded.len() >= 8 {
            break;
        }
    }
    if !loaded.is_empty() {
        return loaded[idx % loaded.len()];
    }
    Model::from_hash(VERIFIED_HUMAN_FALLBACK_MODELS[idx % VERIFIED_HUMAN_FALLBACK_MODELS.len()])
}

// -------------------------------------------------------------------------------------------------
// Store Persistence (`g.store()`)
// -------------------------------------------------------------------------------------------------

fn load_store(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    let store = g.store();
    let mut st = state.borrow_mut();
    if let Some(v) = store.get_i64(STORE_REP) {
        st.rep = v.max(0) as u32;
    }
    if let Some(v) = store.get_i64(STORE_ALIGNMENT) {
        st.alignment = (v as i32).clamp(-100, 100);
    }
    if let Some(v) = store.get_i64(STORE_LETHALITY) {
        st.lethality = LethalityDirective::from_u8(v.max(0) as u8);
    }
    if let Some(v) = store.get_i64(STORE_FENCE) {
        st.fence = FenceDirective::from_u8(v.max(0) as u8);
    }
    if let Some(v) = store.get_i64(STORE_NEXT_ID) {
        st.next_id = v.max(1) as u32;
    }
    if let Some(v) = store.get_i64(STORE_TOTAL_EARNED) {
        st.total_earned = v.max(0) as u64;
    }
    if let Some(v) = store.get_i64(STORE_TOTAL_OPS) {
        st.total_ops = v.max(0) as u32;
    }
    if let Some(raw) = store.get(STORE_SOLDIERS) {
        st.soldiers = decode_soldiers(&raw);
    }
    if let Some(raw) = store.get(STORE_MANAGERS) {
        st.managers = decode_managers(&raw);
    }
    if let Some(raw) = store.get(STORE_OPS_LOG) {
        st.ops_log = decode_ops_log(&raw);
    }
}

fn save_store(g: &Game<'_>, st: &ModState) {
    let store = g.store();
    let _ = store.set(STORE_REP, st.rep);
    let _ = store.set(STORE_ALIGNMENT, st.alignment);
    let _ = store.set(STORE_LETHALITY, st.lethality.to_u8());
    let _ = store.set(STORE_FENCE, st.fence.to_u8());
    let _ = store.set(STORE_NEXT_ID, st.next_id);
    let _ = store.set(STORE_TOTAL_EARNED, st.total_earned);
    let _ = store.set(STORE_TOTAL_OPS, st.total_ops);
    let _ = store.set(STORE_SOLDIERS, encode_soldiers(&st.soldiers));
    let _ = store.set(STORE_MANAGERS, encode_managers(&st.managers));
    let _ = store.set(STORE_OPS_LOG, encode_ops_log(&st.ops_log));
    let _ = store.save();
}

// -------------------------------------------------------------------------------------------------
// Core Gameplay Actions
// -------------------------------------------------------------------------------------------------

/// Scans nearby living human NPCs (`<= 12m`, skipping player/partner/cops/non-humans/backup)
/// and caches their deterministic syndicate dossiers. Pressing `Alt+O` a second time within 15s
/// while near the same willing top prospect recruits them on the spot!
fn action_scan_nearby(g: &Game<'_>, state: &Rc<RefCell<ModState>>, allow_quick_recruit: bool) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let me_h = me.handle()?;
    let sec_h = secondary_player_ped_handle(g);
    let now = g.now_ms();

    let backup_handles: Vec<ScriptHandle> = state
        .borrow()
        .backup_members
        .iter()
        .map(|b| b.handle)
        .collect();

    let mut found: Vec<ScannedProspect> = Vec::new();
    for ped in g.peds_near(me_pos, SCAN_RADIUS_M) {
        let Ok(ph) = ped.handle() else { continue };
        if ph == me_h || is_partner_ped(&ped, sec_h) || backup_handles.contains(&ph) {
            continue;
        }
        if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
            continue;
        }
        let model_hash = ped.model().map(|m| m.hash()).unwrap_or(0);
        if is_leo_or_security_model(model_hash) {
            continue;
        }
        let Ok(pos) = ped.position() else { continue };
        let dist = me_pos.distance(pos);
        if dist > SCAN_RADIUS_M {
            continue;
        }
        let in_interior = ped.entity().interior().ok().flatten().is_some();
        let profile = roll_npc_prospect(model_hash, ph.0[0] ^ ph.0[1], in_interior);
        found.push(ScannedProspect {
            handle: ph,
            distance_m: dist as u32,
            profile,
        });
    }

    found.sort_by_key(|p| {
        let prio = match p.profile.disposition {
            Disposition::OperationsManager => 0u8,
            Disposition::EliteSoldier => 1,
            Disposition::WillingSoldier => 2,
            Disposition::Uninterested => 3,
        };
        (prio, p.distance_m)
    });
    found.truncate(8);

    if found.is_empty() {
        let mut st = state.borrow_mut();
        st.scanned.clear();
        st.last_quick_scan_handle = None;
        return g.notify("Scan: No eligible civilian NPCs within 12m.");
    }

    let top = found[0].clone();
    let should_quick_recruit = allow_quick_recruit && {
        let st = state.borrow();
        st.last_quick_scan_handle == Some(top.handle)
            && now.saturating_sub(st.last_quick_scan_ms) <= QUICK_RECRUIT_WINDOW_MS
            && top.profile.disposition != Disposition::Uninterested
    };

    {
        let mut st = state.borrow_mut();
        st.scanned = found;
        st.last_quick_scan_handle = Some(top.handle);
        st.last_quick_scan_ms = now;
    }

    if should_quick_recruit {
        return recruit_prospect_at(g, state, 0);
    }

    let msg = match top.profile.disposition {
        Disposition::Uninterested => format!(
            "Scan ({}m): {} - Uninterested in syndicate work.",
            top.distance_m, top.profile.codename
        ),
        disp => {
            let st = state.borrow();
            match check_can_recruit(disp, st.rep, st.soldiers.len(), st.managers.len()) {
                Ok(()) => format!(
                    "Scan ({}m): [{}] {} | CMB {} STL {} DRV {} | Cut {}% - scan again to recruit",
                    top.distance_m,
                    disp.label(),
                    top.profile.codename,
                    top.profile.combat,
                    top.profile.stealth,
                    top.profile.driving,
                    top.profile.cut_pct
                ),
                Err(RecruitBlocked::NeedsRep(req)) => format!(
                    "Scan ({}m): [{}] {} - Requires {} Rep (Current: {}).",
                    top.distance_m,
                    disp.label(),
                    top.profile.codename,
                    req,
                    st.rep
                ),
                Err(RecruitBlocked::SoldierRosterFull(cap)) => format!(
                    "Scan: [{}] {} - Soldier roster full ({}/{}). Raise Rep!",
                    disp.label(),
                    top.profile.codename,
                    st.soldiers.len(),
                    cap
                ),
                Err(RecruitBlocked::ManagerRosterFull(cap)) => format!(
                    "Scan: [{}] {} - Manager slots full ({}/{}).",
                    disp.label(),
                    top.profile.codename,
                    st.managers.len(),
                    cap
                ),
                Err(RecruitBlocked::Uninterested) => String::new(),
            }
        }
    };
    let _ = g.subtitle(&msg, 5000);
    Ok(())
}

fn recruit_prospect_at(g: &Game<'_>, state: &Rc<RefCell<ModState>>, idx: usize) -> Result<()> {
    let mut st = state.borrow_mut();
    let Some(prospect) = st.scanned.get(idx).cloned() else {
        return g.notify("No scanned prospect selected.");
    };

    if let Err(reason) = check_can_recruit(
        prospect.profile.disposition,
        st.rep,
        st.soldiers.len(),
        st.managers.len(),
    ) {
        let msg = match reason {
            RecruitBlocked::Uninterested => format!("{} is uninterested in joining.", prospect.profile.codename),
            RecruitBlocked::NeedsRep(req) => format!(
                "{} requires {} Rep to recruit (you have {} Rep).",
                prospect.profile.codename, req, st.rep
            ),
            RecruitBlocked::SoldierRosterFull(cap) => {
                format!("Soldier roster full ({}/{}). Earn more Rep to expand!", st.soldiers.len(), cap)
            }
            RecruitBlocked::ManagerRosterFull(cap) => {
                format!("Operations Manager slots full ({}/{}). Earn more Rep!", st.managers.len(), cap)
            }
        };
        return g.notify(&msg);
    }

    let id = st.next_id;
    st.next_id = st.next_id.saturating_add(1);
    st.scanned.remove(idx);
    st.last_quick_scan_handle = None;

    let msg = match prospect.profile.disposition {
        Disposition::OperationsManager => {
            let mgr = OperationsManager {
                id,
                codename: prospect.profile.codename.clone(),
                cut_pct: prospect.profile.cut_pct,
                order: ManagerOrder::Idle,
                last_dispatch_ms: 0,
                ops_managed: 0,
            };
            let line = format!(
                "Recruited Operations Manager {} (Cut {}%). Give them a standing order on the Managers page.",
                mgr.codename, mgr.cut_pct
            );
            st.managers.push(mgr);
            st.push_log(format!("[RECRUIT] +Manager {}", prospect.profile.codename));
            line
        }
        Disposition::WillingSoldier | Disposition::EliteSoldier => {
            let elite = prospect.profile.disposition == Disposition::EliteSoldier;
            let soldier = Soldier {
                id,
                codename: prospect.profile.codename.clone(),
                elite,
                combat: prospect.profile.combat,
                stealth: prospect.profile.stealth,
                driving: prospect.profile.driving,
                cut_pct: prospect.profile.cut_pct,
                model_hash: prospect.profile.model_hash,
                missions_done: 0,
                status: SoldierStatus::Available,
            };
            let mut line = format!(
                "Recruited {} (CMB {} STL {} DRV {} | Cut {}%)",
                soldier.codename, soldier.combat, soldier.stealth, soldier.driving, soldier.cut_pct
            );
            st.soldiers.push(soldier);
            st.push_log(format!("[RECRUIT] +Soldier {}", prospect.profile.codename));
            // The recruit is the NPC you just talked to: they fall in behind you if there is room.
            if st.backup_members.len() < st.max_backup {
                prune_backup(g, &mut st);
                if let Some(ped) = g.ped_from_handle(prospect.handle).filter(|p| is_ped_living(p)) {
                    if enlist_backup(g, &mut st, &ped, id) {
                        let _ = restart_backup_squad(g, &mut st);
                        line.push_str(" - following you");
                    }
                }
            }
            line
        }
        Disposition::Uninterested => return Ok(()),
    };

    save_store(g, &st);
    drop(st);
    let _ = g.subtitle(&msg, 4500);
    viper::log!("crime-syndicate: {}", msg);
    Ok(())
}

/// Dispatches 1–5 available soldiers on the selected squad mission.
fn action_dispatch_selected_mission(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let now = g.now_ms();
    let waypoint = g.waypoint();

    let mut st = state.borrow_mut();
    st.last_waypoint = waypoint;
    let kind = st.selected_mission;
    let want = st.selected_squad_size.clamp(1, MAX_SQUAD_DISPATCH);

    let mut chosen_ids: Vec<u32> = Vec::new();
    for s in &st.soldiers {
        if matches!(s.status, SoldierStatus::Available) {
            chosen_ids.push(s.id);
            if chosen_ids.len() >= want {
                break;
            }
        }
    }
    if chosen_ids.is_empty() {
        return g.notify("No Available soldiers! Recruit crew or wait for active ops to return.");
    }

    let target_label = match st.selected_target {
        MissionTarget::MapWaypoint => match waypoint {
            Some((wx, wy)) => format!("Waypoint ({:.0}, {:.0})", wx, wy),
            None => String::from("Vice Beach Sector (No Waypoint)"),
        },
        other => String::from(other.label()),
    };

    let dur = st.mission_duration_ms(kind);
    let complete_at_ms = now.saturating_add(dur);
    for s in &mut st.soldiers {
        if chosen_ids.contains(&s.id) {
            s.status = SoldierStatus::OnMission {
                return_at_ms: complete_at_ms,
            };
        }
    }

    let lethality = st.lethality;
    let fence = st.fence;
    let count = chosen_ids.len();

    st.active_missions.push(ActiveMission {
        kind,
        target_label: target_label.clone(),
        soldier_ids: chosen_ids,
        manager_id: None,
        manager_cut_pct: 0,
        lethality,
        fence,
        started_ms: now,
        complete_at_ms,
    });

    let log_entry = format!(
        "[DISPATCH] {} ({} crew) -> {} [{}]",
        kind.label(),
        count,
        target_label,
        lethality.label()
    );
    st.push_log(log_entry.clone());
    save_store(g, &st);
    drop(st);

    let msg = format!(
        "Syndicate: Dispatched {} soldier(s) on {} @ {} (~{}s).",
        count,
        kind.label(),
        target_label,
        dur / 1000
    );
    let _ = g.subtitle(&msg, 4500);
    viper::log!("crime-syndicate: {}", msg);
    Ok(())
}

/// Makes `ped` one of the player's followers for soldier `sid`: player relationship group, a
/// weapon matching their combat stat, a green named blip. The caller restarts the squad.
fn enlist_backup(g: &Game<'_>, st: &mut ModState, ped: &Ped<'_>, sid: u32) -> bool {
    let Some(sol) = st.soldiers.iter().find(|s| s.id == sid) else {
        return false;
    };
    let (name, combat) = (sol.codename.clone(), sol.combat);
    let Ok(h) = ped.handle() else { return false };
    let _ = ped.clear_tasks();
    let _ = ped.set_relationship_group(RelationshipGroup::PLAYER);
    if let Some(w) = pick_backup_weapon(g, combat) {
        let _ = g.give_weapon(ped, w, BACKUP_AMMO);
    }
    let blip = g.add_blip_on_ped(BlipType::LOCATION, ped).ok();
    if let Some(b) = blip {
        let _ = g.set_blip_style(b, BlipType::GREEN, true);
        let _ = g.set_blip_name(b, &name);
    }
    st.backup_members.push(ActiveBackupMember {
        soldier_id: sid,
        handle: h,
        blip,
    });
    if let Some(s) = st.soldiers.iter_mut().find(|s| s.id == sid) {
        s.status = SoldierStatus::StreetBackup;
    }
    true
}

/// Spawns Available soldiers next to the player as followers: all free slots (`only` = None) or
/// just one soldier.
fn action_call_street_backup(g: &Game<'_>, state: &Rc<RefCell<ModState>>, only: Option<u32>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let me_heading = me.heading()?;

    let mut st = state.borrow_mut();
    prune_backup(g, &mut st);

    let cap = st.max_backup;
    let slots_left = cap.saturating_sub(st.backup_members.len());
    if slots_left == 0 {
        return g.notify(&format!("Your backup is already at the limit ({cap}/{cap})."));
    }

    let candidates: Vec<(u32, u64)> = st
        .soldiers
        .iter()
        .filter(|s| matches!(s.status, SoldierStatus::Available))
        .filter(|s| only.is_none_or(|id| id == s.id))
        .take(slots_left)
        .map(|s| (s.id, s.model_hash))
        .collect();

    if candidates.is_empty() {
        return g.notify(if only.is_some() {
            "That soldier is not Available right now."
        } else {
            "No Available soldiers to call. Recruit crew first (Alt+O near NPCs)."
        });
    }

    let mut spawned_count = 0usize;
    let offsets: [(f32, f32); 3] = [(2.2, -2.0), (-2.2, -2.0), (0.0, -3.4)];

    for (i, (sid, model_hash)) in candidates.into_iter().enumerate() {
        let (ox, oy) = offsets[(st.backup_members.len() + i) % offsets.len()];
        let sx = me_pos.x + ox;
        let sy = me_pos.y + oy;
        let sz = resolve_ground_z(g, sx, sy, me_pos.z);
        let at = Vec3::new(sx, sy, sz);
        // Their own face first; while it streams in, a human model already loaded nearby.
        let own = (model_hash != 0 && !is_leo_or_security_model(model_hash))
            .then(|| g.spawn_ped(Model::from_hash(model_hash), at, me_heading));
        let spawned = match own {
            Some(Ok(p)) => Ok(p),
            _ => g.spawn_ped(pick_human_spawn_model(g, me_pos, model_hash, i), at, me_heading),
        };
        match spawned {
            Ok(ped) => {
                if enlist_backup(g, &mut st, &ped, sid) {
                    spawned_count += 1;
                }
            }
            Err(viper::Error::ModelStreaming) if spawned_count == 0 => {
                return Err(viper::Error::ModelStreaming);
            }
            Err(e) => viper::log!("crime-syndicate: backup spawn failed: {e:?}"),
        }
    }

    if spawned_count == 0 {
        return g.notify("Could not call backup right now. Try again on open ground.");
    }

    restart_backup_squad(g, &mut st)?;
    let total_deployed = st.backup_members.len();
    st.push_log(format!("[BACKUP] {} soldier(s) with the boss", total_deployed));
    drop(st);

    let _ = g.subtitle(
        &format!("Crime Syndicate: {total_deployed} soldier(s) with you."),
        4000,
    );
    Ok(())
}

fn restart_backup_squad(g: &Game<'_>, st: &mut ModState) -> Result<()> {
    if let Some(id) = st.backup_squad_task.take() {
        g.cancel(id);
    }
    if st.backup_members.is_empty() {
        return Ok(());
    }
    let me = g.player()?;
    let mut squad = g
        .squad(&me)?
        .formation(Formation::Wedge, BACKUP_SPACING_M)
        .gait(Gait::Run);
    if !st.hang_out {
        squad = squad.defend(BACKUP_DEFEND_RADIUS_M);
    }
    for b in &st.backup_members {
        if let Some(p) = g.ped_from_handle(b.handle) {
            squad = squad.member(&p)?;
        }
    }
    st.backup_squad_task = Some(squad.start());
    Ok(())
}

/// Forgets backup whose ped is gone. A ped that died is KIA (off the roster); a ped the game
/// removed (despawned) just went home (Available).
fn prune_backup(g: &Game<'_>, st: &mut ModState) {
    let mut kia: Vec<u32> = Vec::new();
    let mut home: Vec<u32> = Vec::new();
    st.backup_members.retain(|b| {
        let keep = match g.ped_from_handle(b.handle) {
            Some(p) if is_ped_living(&p) => true,
            Some(_) => {
                kia.push(b.soldier_id);
                false
            }
            None => {
                home.push(b.soldier_id);
                false
            }
        };
        if !keep {
            if let Some(bl) = b.blip {
                let _ = g.remove_blip(bl);
            }
        }
        keep
    });
    for sid in home {
        if let Some(s) = st.soldiers.iter_mut().find(|s| s.id == sid) {
            s.status = SoldierStatus::Available;
        }
    }
    let mut lost: Vec<String> = Vec::new();
    st.soldiers.retain(|s| {
        if kia.contains(&s.id) {
            lost.push(s.codename.clone());
            false
        } else {
            true
        }
    });
    for name in &lost {
        st.push_log(format!("[KIA] {name} died in the street"));
    }
    if !lost.is_empty() {
        let _ = g.notify(&format!("Crime Syndicate: {} killed in action.", lost.join(", ")));
        save_store(g, st);
    }
    if st.backup_members.is_empty() {
        if let Some(task) = st.backup_squad_task.take() {
            g.cancel(task);
        }
    }
}

/// Sends backup away (all, or one soldier) and returns them to `Available`. `delete_peds` removes
/// them from the world instead (hot reload / unload).
fn dismiss_street_backup(g: &Game<'_>, state: &Rc<RefCell<ModState>>, only: Option<u32>, delete_peds: bool) -> usize {
    let mut st = state.borrow_mut();
    let mut leaving: Vec<ActiveBackupMember> = Vec::new();
    let mut kept: Vec<ActiveBackupMember> = Vec::new();
    for b in st.backup_members.drain(..) {
        if only.is_none_or(|id| id == b.soldier_id) {
            leaving.push(b);
        } else {
            kept.push(b);
        }
    }
    st.backup_members = kept;
    let count = leaving.len();
    for b in leaving {
        if let Some(bl) = b.blip {
            let _ = g.remove_blip(bl);
        }
        if let Some(ped) = g.ped_from_handle(b.handle) {
            if delete_peds {
                let _ = ped.entity().delete();
            } else if is_ped_living(&ped) {
                let _ = ped.clear_tasks();
                let _ = ped.wander();
            }
        }
        if let Some(s) = st.soldiers.iter_mut().find(|s| s.id == b.soldier_id) {
            if matches!(s.status, SoldierStatus::StreetBackup) {
                s.status = SoldierStatus::Available;
            }
        }
    }
    if st.backup_members.is_empty() {
        if let Some(id) = st.backup_squad_task.take() {
            g.cancel(id);
        }
    } else if count > 0 && !delete_peds {
        let _ = restart_backup_squad(g, &mut st);
    }
    count
}

fn soldier_index(st: &ModState, sid: u32) -> Option<usize> {
    st.soldiers.iter().position(|s| s.id == sid)
}

/// Pays an Imprisoned soldier's bail from the player's cash.
fn action_pay_bail(g: &Game<'_>, state: &Rc<RefCell<ModState>>, sid: u32) -> Result<()> {
    let me = g.player()?;
    let mut st = state.borrow_mut();
    let Some(idx) = soldier_index(&st, sid) else { return Ok(()) };
    let s = st.soldiers[idx].clone();
    let SoldierStatus::Imprisoned { bail_cost } = s.status else {
        return g.notify(&format!("{} is not in jail.", s.codename));
    };
    let cash = me.cash().unwrap_or(0);
    if cash < bail_cost {
        return g.notify(&format!(
            "Need ${} cash to bail out {} (you have ${}).",
            bail_cost, s.codename, cash
        ));
    }
    if me.remove_item(Item::CURRENCY_CASH, bail_cost).is_err() {
        return g.notify("Could not take the bail money from your wallet.");
    }
    st.soldiers[idx].status = SoldierStatus::Available;
    st.push_log(format!("[BAIL] Bailed out {} for ${}", s.codename, bail_cost));
    save_store(g, &st);
    drop(st);
    let _ = g.subtitle(&format!("Paid ${} bail. {} is back on the street.", bail_cost, s.codename), 4000);
    Ok(())
}

/// Removes an Available soldier from the crew for good.
fn action_remove_soldier(g: &Game<'_>, state: &Rc<RefCell<ModState>>, sid: u32) -> Result<()> {
    let mut st = state.borrow_mut();
    let Some(idx) = soldier_index(&st, sid) else { return Ok(()) };
    match st.soldiers[idx].status {
        SoldierStatus::Available | SoldierStatus::Imprisoned { .. } => {
            let removed = st.soldiers.remove(idx);
            st.selected_soldier = None;
            st.push_log(format!("[ROSTER] Cut {} loose", removed.codename));
            save_store(g, &st);
            drop(st);
            g.notify(&format!("{} is no longer in your crew.", removed.codename))
        }
        SoldierStatus::OnMission { .. } => g.notify("They are out on a job. Wait until they return."),
        SoldierStatus::StreetBackup => g.notify("Send them home first."),
    }
}

/// Debug submenu actions (testing aids requested by players).
fn debug_action(g: &Game<'_>, state: &Rc<RefCell<ModState>>, row: usize) -> Result<()> {
    if row == ROW_DBG_FINISH_JOBS {
        let now = g.now_ms();
        let missions: Vec<ActiveMission> = state.borrow_mut().active_missions.drain(..).collect();
        let n = missions.len();
        for mission in missions {
            finish_mission(g, state, mission, now);
        }
        return g.notify(&format!("[Debug] Finished {} running job(s).", n));
    }
    let mut st = state.borrow_mut();
    let msg = match row {
        ROW_DBG_REP_50 | ROW_DBG_REP_250 | ROW_DBG_REP_1000 => {
            let add = match row {
                ROW_DBG_REP_50 => 50,
                ROW_DBG_REP_250 => 250,
                _ => 1000,
            };
            st.rep = st.rep.saturating_add(add);
            format!("[Debug] +{} Rep (now {}).", add, st.rep)
        }
        ROW_DBG_REP_ZERO => {
            st.rep = 0;
            String::from("[Debug] Rep set to 0.")
        }
        ROW_DBG_UNLOCK_TIERS => {
            st.rep = st.rep.max(REP_MAX_TIER);
            format!("[Debug] All tiers unlocked (Rep {}).", st.rep)
        }
        ROW_DBG_RELEASE_JAILED => {
            let mut n = 0;
            for s in &mut st.soldiers {
                if matches!(s.status, SoldierStatus::Imprisoned { .. }) {
                    s.status = SoldierStatus::Available;
                    n += 1;
                }
            }
            format!("[Debug] Released {} jailed soldier(s).", n)
        }
        _ => return Ok(()),
    };
    st.push_log(msg.clone());
    save_store(g, &st);
    drop(st);
    g.notify(&msg)
}

// -------------------------------------------------------------------------------------------------
// Periodic Tick Loop (1000ms)
// -------------------------------------------------------------------------------------------------

fn on_tick(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<viper::Flow> {
    let now = g.now_ms();

    // 1. Check for completed squad missions.
    let mut completed: Vec<ActiveMission> = Vec::new();
    {
        let mut st = state.borrow_mut();
        let mut i = 0;
        while i < st.active_missions.len() {
            if now >= st.active_missions[i].complete_at_ms {
                completed.push(st.active_missions.remove(i));
            } else {
                i += 1;
            }
        }
    }

    for mission in completed {
        finish_mission(g, state, mission, now);
    }

    // 2. Run autonomous Operations Managers.
    tick_managers(g, state, now);

    // 3. Forget backup that died (KIA) or was despawned (went home).
    prune_backup(g, &mut state.borrow_mut());

    Ok(viper::Flow::Continue)
}

fn finish_mission(g: &Game<'_>, state: &Rc<RefCell<ModState>>, mission: ActiveMission, now: u64) {
    let mut st = state.borrow_mut();
    let squad_refs: Vec<&Soldier> = st
        .soldiers
        .iter()
        .filter(|s| mission.soldier_ids.contains(&s.id))
        .collect();

    if squad_refs.is_empty() {
        return;
    }

    let seed = now ^ (st.total_ops as u64).wrapping_mul(0x9E37_79B9) ^ (mission.started_ms << 13);
    let res = resolve_squad_mission(
        mission.kind,
        &squad_refs,
        mission.lethality,
        mission.fence,
        mission.manager_cut_pct,
        seed,
    );

    st.alignment = apply_alignment_shift(st.alignment, res.alignment_delta);
    st.total_ops = st.total_ops.saturating_add(1);

    let mgr_tag = mission
        .manager_id
        .and_then(|mid| st.managers.iter_mut().find(|m| m.id == mid))
        .map(|m| {
            m.ops_managed = m.ops_managed.saturating_add(1);
            format!("[{}] ", m.codename)
        })
        .unwrap_or_default();

    let banner = if res.succeeded {
        st.rep = st.rep.saturating_add(res.rep_delta);
        st.total_earned = st.total_earned.saturating_add(res.net_payout as u64);

        for s in &mut st.soldiers {
            if mission.soldier_ids.contains(&s.id) {
                s.status = SoldierStatus::Available;
                s.missions_done = s.missions_done.saturating_add(1);
            }
        }

        let log_line = format!(
            "{}SUCCESS {}: +${} net (+{} Rep) [{}]",
            mgr_tag,
            mission.kind.label(),
            res.net_payout,
            res.rep_delta,
            mission.kind.loot_label()
        );
        st.push_log(log_line);
        save_store(g, &st);
        drop(st);

        if let Ok(me) = g.player() {
            let _ = me.give_cash(res.net_payout);
        }
        format!(
            "Syndicate {}COMPLETE: {} @ {}! Net +${} (after {}% cut) | +{} Rep",
            mgr_tag,
            mission.kind.label(),
            mission.target_label,
            res.net_payout,
            res.total_cut_pct,
            res.rep_delta
        )
    } else {
        let mut jailed_names: Vec<String> = Vec::new();
        let mut kia_names: Vec<String> = Vec::new();
        let mut kia_ids: Vec<u32> = Vec::new();

        for s in &mut st.soldiers {
            if !mission.soldier_ids.contains(&s.id) {
                continue;
            }
            if let Some((_, cas)) = res.casualties.iter().find(|(id, _)| *id == s.id) {
                match *cas {
                    CasualtyKind::Imprisoned { bail_cost } => {
                        s.status = SoldierStatus::Imprisoned { bail_cost };
                        jailed_names.push(format!("{} (${})", s.codename, bail_cost));
                    }
                    CasualtyKind::Kia => {
                        kia_names.push(s.codename.clone());
                        kia_ids.push(s.id);
                    }
                }
            } else {
                s.status = SoldierStatus::Available;
            }
        }
        st.soldiers.retain(|s| !kia_ids.contains(&s.id));

        let mut summary_parts: Vec<String> = Vec::new();
        if !jailed_names.is_empty() {
            summary_parts.push(format!("Jailed: {}", jailed_names.join(", ")));
        }
        if !kia_names.is_empty() {
            summary_parts.push(format!("KIA: {}", kia_names.join(", ")));
        }
        let detail = if summary_parts.is_empty() {
            String::from("Squad escaped empty-handed")
        } else {
            summary_parts.join(" | ")
        };

        st.push_log(format!(
            "{}FAILED {}: {}",
            mgr_tag,
            mission.kind.label(),
            detail
        ));
        save_store(g, &st);
        drop(st);

        format!(
            "Syndicate {}FAILED: {} @ {} - {}",
            mgr_tag,
            mission.kind.label(),
            mission.target_label,
            detail
        )
    };

    let _ = g.subtitle(&banner, 5500);
    viper::log!("crime-syndicate: {}", banner);
}

fn tick_managers(g: &Game<'_>, state: &Rc<RefCell<ModState>>, now: u64) {
    let mut dispatches: Vec<(u32, String, u8, MissionKind, Vec<u32>)> = Vec::new();
    {
        let mut st = state.borrow_mut();
        let lethality = st.lethality;
        let fence = st.fence;

        for idx in 0..st.managers.len() {
            let planned = plan_manager_dispatch(&st.managers[idx], &st.soldiers, now);
            if let Some((kind, soldier_ids)) = planned {
                let dur = st.mission_duration_ms(kind);
                let complete_at_ms = now.saturating_add(dur);
                for s in &mut st.soldiers {
                    if soldier_ids.contains(&s.id) {
                        s.status = SoldierStatus::OnMission {
                            return_at_ms: complete_at_ms,
                        };
                    }
                }
                st.managers[idx].last_dispatch_ms = now;
                let mgr_id = st.managers[idx].id;
                let mgr_name = st.managers[idx].codename.clone();
                let mgr_cut = st.managers[idx].cut_pct;

                st.active_missions.push(ActiveMission {
                    kind,
                    target_label: String::from("Leonida Auto-Op"),
                    soldier_ids: soldier_ids.clone(),
                    manager_id: Some(mgr_id),
                    manager_cut_pct: mgr_cut,
                    lethality,
                    fence,
                    started_ms: now,
                    complete_at_ms,
                });
                st.push_log(format!(
                    "[AUTO {}] Dispatched {} crew -> {}",
                    mgr_name,
                    soldier_ids.len(),
                    kind.label()
                ));
                dispatches.push((mgr_id, mgr_name, mgr_cut, kind, soldier_ids));
            }
        }
    }

    for (_, mgr_name, _, kind, ids) in dispatches {
        let _ = g.notify(&format!(
            "Syndicate [{}]: Auto-dispatched {} soldier(s) on {}.",
            mgr_name,
            ids.len(),
            kind.label()
        ));
    }
}

// -------------------------------------------------------------------------------------------------
// Standardized Mod Menu (`Crime Syndicate v0.1.1`)
// -------------------------------------------------------------------------------------------------

struct SyndicateMenu {
    state: Rc<RefCell<ModState>>,
    last_refresh_ms: u64,
}

impl SyndicateMenu {
    fn new(state: Rc<RefCell<ModState>>) -> Self {
        Self {
            state,
            last_refresh_ms: 0,
        }
    }

    fn build_main_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let avail = st.available_soldier_count();
        let cap_s = max_soldiers_for_rep(st.rep);
        let cap_m = max_managers_for_rep(st.rep);
        let status = format!(
            "Rep {} | {} ({:+}) | Crew {}/{}/{} | Ops {}",
            st.rep,
            alignment_label(st.alignment),
            st.alignment,
            avail,
            st.soldiers.len(),
            cap_s,
            st.active_missions.len()
        );
        let backup_detail = format!("{}/{}", st.backup_members.len(), st.max_backup);
        let prospects_detail = format!("{} found", st.scanned.len());
        let managers_detail = format!("{}/{}", st.managers.len(), cap_m);

        vec![
            Row::action(status).description(format!(
                "Lifetime Syndicate Earnings: ${} ({} ops completed)",
                st.total_earned, st.total_ops
            )),
            Row::action("Scan Nearby NPCs (Alt+O)")
                .detail("<= 12m")
                .description("Scans nearby living human NPCs for Soldiers & Operations Managers."),
            Row::submenu("Scan & Recruit")
                .detail(prospects_detail)
                .description("Inspect scanned dossiers and recruit willing soldiers or managers."),
            Row::submenu("Dispatch Squad Mission")
                .detail(format!("{} active", st.active_missions.len()))
                .description("Send 1-5 available soldiers to your Waypoint or Leonida targets."),
            Row::submenu("Crew Roster & Bailouts")
                .detail(format!("{}/{}", st.soldiers.len(), cap_s))
                .description("Each soldier's page: call them, send them home, pay bail or cut them loose."),
            Row::submenu("Operations Managers")
                .detail(managers_detail)
                .description("Assign standing orders for autonomous background syndicate ops."),
            Row::action("Call Backup (Alt+I)")
                .detail(backup_detail)
                .description("Spawns Available soldiers next to you, armed; they follow you and ride along."),
            Row::action("Send Backup Home (Alt+U)")
                .description("Your followers walk off and are Available again."),
            Row::action("Backup Stance")
                .detail(if st.hang_out { "Hang Out" } else { "Reinforcements" })
                .description("Reinforcements fight back when you get hurt; Hang Out only follows you."),
            Row::action("Lethality Directive")
                .detail(st.lethality.label())
                .description("Shifts mission odds, KIA vs jail risk, and Professional/Ruthless Alignment."),
            Row::action("Fence / Loot Buyer")
                .detail(st.fence.label())
                .description("Controls how squads liquidate loot: fast & safe vs high-value risk."),
            Row::submenu("Crew Group Chat (Ops Log)")
                .detail(format!("{} msgs", st.ops_log.len()))
                .description("Recent dispatches, payouts, bailouts, and manager reports."),
            Row::submenu("Debug")
                .detail(format!("Rep {}", st.rep))
                .description("Testing tools: add or reset Rep, unlock tiers, finish jobs, release jailed crew."),
        ]
    }

    fn build_debug_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let jailed = st
            .soldiers
            .iter()
            .filter(|s| matches!(s.status, SoldierStatus::Imprisoned { .. }))
            .count();
        let rep = format!("Rep {}", st.rep);
        vec![
            Row::action("+50 Rep").detail(rep.clone()).description("Add 50 Rep."),
            Row::action("+250 Rep").detail(rep.clone()).description("Add 250 Rep."),
            Row::action("+1000 Rep").detail(rep.clone()).description("Add 1000 Rep."),
            Row::action("Set Rep to 0").detail(rep).description("Reset Rep to 0 (crew you already have stays)."),
            Row::action("Unlock All Tiers")
                .detail(format!("{} Rep", REP_MAX_TIER))
                .description("Raise Rep to the top tier: elite soldiers, 12 crew and 3 managers."),
            Row::action("Finish Running Jobs Now")
                .detail(format!("{} active", st.active_missions.len()))
                .description("Resolve every running squad job immediately (normal success/fail rolls)."),
            Row::action("Release All Jailed")
                .detail(format!("{} jailed", jailed))
                .description("Free every jailed soldier without paying bail."),
        ]
    }

    fn build_prospect_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        if st.scanned.is_empty() {
            return vec![Row::action("No prospects scanned - press Alt+O near NPCs.")];
        }
        st.scanned
            .iter()
            .map(|p| {
                let d = p.profile.disposition;
                let detail = match check_can_recruit(d, st.rep, st.soldiers.len(), st.managers.len()) {
                    Ok(()) => format!("Recruit ({}% cut)", p.profile.cut_pct),
                    Err(RecruitBlocked::Uninterested) => String::from("Uninterested"),
                    Err(RecruitBlocked::NeedsRep(r)) => format!("Needs {} Rep", r),
                    Err(RecruitBlocked::SoldierRosterFull(_)) => String::from("Crew Full"),
                    Err(RecruitBlocked::ManagerRosterFull(_)) => String::from("Mgrs Full"),
                };
                Row::action(format!("[{}] {} ({}m)", d.label(), p.profile.codename, p.distance_m))
                    .detail(detail)
                    .description(format!(
                        "Stats: CMB {} | STL {} | DRV {} | Cut {}%",
                        p.profile.combat, p.profile.stealth, p.profile.driving, p.profile.cut_pct
                    ))
            })
            .collect()
    }

    fn build_dispatch_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let avail_refs: Vec<&Soldier> = st
            .soldiers
            .iter()
            .filter(|s| matches!(s.status, SoldierStatus::Available))
            .take(st.selected_squad_size.clamp(1, MAX_SQUAD_DISPATCH))
            .collect();
        let odds = compute_success_chance_pct(st.selected_mission, &avail_refs, st.lethality, st.fence);
        let (min_p, max_p) = st.selected_mission.base_payout_range();
        let target_detail = match st.selected_target {
            MissionTarget::MapWaypoint => match st.last_waypoint {
                Some((wx, wy)) => format!("WP ({:.0}, {:.0})", wx, wy),
                None => String::from("Map Waypoint (Unset)"),
            },
            other => String::from(other.label()),
        };

        vec![
            Row::action("Mission Type")
                .detail(st.selected_mission.label())
                .description(format!(
                    "Loot: {} | Base ${}-${} | +{} Rep",
                    st.selected_mission.loot_label(),
                    min_p,
                    max_p,
                    st.selected_mission.rep_reward()
                )),
            Row::action("Target Location")
                .detail(target_detail)
                .description("Select to cycle between Map Waypoint and Leonida targets."),
            Row::action("Squad Size (1-5)")
                .detail(format!("{} (Avail: {})", st.selected_squad_size, st.available_soldier_count()))
                .description("One carload of up to 5 available soldiers."),
            Row::action(format!("Est. Success Odds: {}% ({} assigned)", odds, avail_refs.len()))
                .detail(st.fence.label())
                .description(format!("Lethality: {}", st.lethality.label())),
            Row::action(">> DISPATCH SQUAD NOW <<")
                .description("Sends the squad out now (an off-screen timed job)."),
        ]
    }

    fn build_roster_rows(&self, now_ms: u64) -> Vec<Row> {
        let st = self.state.borrow();
        if st.soldiers.is_empty() {
            return vec![Row::action("No soldiers recruited yet - scan NPCs with Alt+O!")];
        }
        st.soldiers
            .iter()
            .map(|s| {
                let (status_detail, desc) = match s.status {
                    SoldierStatus::Available => (
                        format!("Available ({}% cut)", s.cut_pct),
                        format!(
                            "CMB {} | STL {} | DRV {} | Ops {}",
                            s.combat, s.stealth, s.driving, s.missions_done
                        ),
                    ),
                    SoldierStatus::OnMission { return_at_ms } => {
                        let rem = return_at_ms.saturating_sub(now_ms) / 1000;
                        (
                            format!("On Op ({}s)", rem),
                            format!("CMB {} | STL {} | DRV {}", s.combat, s.stealth, s.driving),
                        )
                    }
                    SoldierStatus::StreetBackup => (
                        String::from("Street Backup"),
                        String::from("With you right now."),
                    ),
                    SoldierStatus::Imprisoned { bail_cost } => (
                        format!("JAILED - Bail ${}", bail_cost),
                        format!("In jail. Bail is ${} from your cash.", bail_cost),
                    ),
                };
                Row::action(s.codename.clone())
                    .detail(status_detail)
                    .description(desc)
            })
            .collect()
    }

    fn build_soldier_rows(&self, now_ms: u64) -> Vec<Row> {
        let st = self.state.borrow();
        let Some(s) = st.selected_soldier.and_then(|id| st.soldiers.iter().find(|s| s.id == id)) else {
            return vec![Row::action("This soldier is no longer in your crew.")];
        };
        let status = match s.status {
            SoldierStatus::Available => String::from("Available"),
            SoldierStatus::OnMission { return_at_ms } => {
                format!("On a job ({}s left)", return_at_ms.saturating_sub(now_ms) / 1000)
            }
            SoldierStatus::StreetBackup => String::from("With you"),
            SoldierStatus::Imprisoned { bail_cost } => format!("In jail (bail ${bail_cost})"),
        };
        let yes_no = |b: bool, yes: &str| String::from(if b { yes } else { "-" });
        vec![
            Row::action(format!("{}{}", s.codename, if s.elite { " (Elite)" } else { "" }))
                .detail(status)
                .description(format!(
                    "CMB {} | STL {} | DRV {} | Cut {}% | {} jobs done",
                    s.combat, s.stealth, s.driving, s.cut_pct, s.missions_done
                )),
            Row::action("\"Come to me\"")
                .detail(yes_no(matches!(s.status, SoldierStatus::Available), "Call"))
                .description("Calls just this soldier to your side as backup."),
            Row::action("\"Go home\"")
                .detail(yes_no(matches!(s.status, SoldierStatus::StreetBackup), "Send"))
                .description("This soldier leaves you and is Available again."),
            Row::action("Pay bail")
                .detail(match s.status {
                    SoldierStatus::Imprisoned { bail_cost } => format!("${bail_cost}"),
                    _ => String::from("-"),
                })
                .description("Pays their bail from your cash."),
            Row::action("Cut loose")
                .detail("Remove")
                .description("Removes them from the crew for good."),
        ]
    }

    fn build_manager_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let cap = max_managers_for_rep(st.rep);
        if st.managers.is_empty() {
            let hint = if cap == 0 {
                format!("Unlock Managers at {} Rep (Current: {})", REP_MANAGER_UNLOCK, st.rep)
            } else {
                String::from("Scan NPCs with Alt+O to find an Operations Manager!")
            };
            return vec![Row::action(hint)];
        }
        st.managers
            .iter()
            .map(|m| {
                Row::action(m.codename.clone())
                    .detail(m.order.label())
                    .description(format!(
                        "Cut {}% | Managed {} ops - Select to cycle standing order",
                        m.cut_pct, m.ops_managed
                    ))
            })
            .collect()
    }

    fn build_ops_log_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        if st.ops_log.is_empty() {
            return vec![Row::action("No messages yet.")];
        }
        st.ops_log
            .iter()
            .enumerate()
            .map(|(i, line)| Row::action(format!("{}. {}", i + 1, line)))
            .collect()
    }

    fn refresh_current_page(&self, g: &Game<'_>, m: &mut Menu) {
        let now = g.now_ms();
        let Some(page_id) = m.page().map(|p| p.id) else {
            return;
        };
        let rows = match page_id {
            PAGE_MAIN => self.build_main_rows(),
            PAGE_PROSPECTS => self.build_prospect_rows(),
            PAGE_DISPATCH => {
                self.state.borrow_mut().last_waypoint = g.waypoint();
                self.build_dispatch_rows()
            }
            PAGE_ROSTER => self.build_roster_rows(now),
            PAGE_SOLDIER => self.build_soldier_rows(now),
            PAGE_MANAGERS => self.build_manager_rows(),
            PAGE_OPS_LOG => self.build_ops_log_rows(),
            PAGE_DEBUG => self.build_debug_rows(),
            _ => return,
        };
        if let Some(p) = m.page_mut() {
            p.set_rows(rows);
        }
    }
}

impl MenuHandler for SyndicateMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        self.last_refresh_ms = g.now_ms();
        self.state.borrow_mut().last_waypoint = g.waypoint();
        Ok(Page::new(
            PAGE_MAIN,
            format!("Crime Syndicate v{MOD_VERSION}"),
            self.build_main_rows(),
        ))
    }

    fn event(&mut self, g: &Game<'_>, m: &mut Menu, event: Event) -> Result<()> {
        let Event::Selected { page, row } = event else {
            return Ok(());
        };

        match page {
            PAGE_MAIN => match row {
                ROW_MAIN_STATUS => {}
                ROW_MAIN_SCAN => {
                    action_scan_nearby(g, &self.state, false)?;
                }
                ROW_MAIN_PROSPECTS => {
                    m.push(Page::new(
                        PAGE_PROSPECTS,
                        "Scan & Recruit",
                        self.build_prospect_rows(),
                    ));
                    return Ok(());
                }
                ROW_MAIN_DISPATCH => {
                    self.state.borrow_mut().last_waypoint = g.waypoint();
                    m.push(Page::new(
                        PAGE_DISPATCH,
                        "Dispatch Squad Mission",
                        self.build_dispatch_rows(),
                    ));
                    return Ok(());
                }
                ROW_MAIN_ROSTER => {
                    m.push(Page::new(
                        PAGE_ROSTER,
                        "Crew Roster & Bailouts",
                        self.build_roster_rows(g.now_ms()),
                    ));
                    return Ok(());
                }
                ROW_MAIN_MANAGERS => {
                    m.push(Page::new(
                        PAGE_MANAGERS,
                        "Operations Managers",
                        self.build_manager_rows(),
                    ));
                    return Ok(());
                }
                ROW_MAIN_BACKUP_CALL => {
                    action_call_street_backup(g, &self.state, None)?;
                }
                ROW_MAIN_BACKUP_DISMISS => {
                    let n = dismiss_street_backup(g, &self.state, None, false);
                    let _ = g.notify(&format!("Sent {} soldier(s) home.", n));
                }
                ROW_MAIN_STANCE => {
                    let mut st = self.state.borrow_mut();
                    st.hang_out = !st.hang_out;
                    let _ = restart_backup_squad(g, &mut st);
                }
                ROW_MAIN_LETHALITY => {
                    let mut st = self.state.borrow_mut();
                    st.lethality = st.lethality.cycle();
                    save_store(g, &st);
                }
                ROW_MAIN_FENCE => {
                    let mut st = self.state.borrow_mut();
                    st.fence = st.fence.cycle();
                    save_store(g, &st);
                }
                ROW_MAIN_OPS_LOG => {
                    m.push(Page::new(
                        PAGE_OPS_LOG,
                        "Crew Group Chat (Ops Log)",
                        self.build_ops_log_rows(),
                    ));
                    return Ok(());
                }
                ROW_MAIN_DEBUG => {
                    m.push(Page::new(PAGE_DEBUG, "Debug", self.build_debug_rows()));
                    return Ok(());
                }
                _ => {}
            },
            PAGE_DEBUG => debug_action(g, &self.state, row)?,
            PAGE_PROSPECTS => {
                recruit_prospect_at(g, &self.state, row)?;
            }
            PAGE_DISPATCH => match row {
                ROW_DISP_MISSION => {
                    let mut st = self.state.borrow_mut();
                    st.selected_mission = st.selected_mission.cycle();
                }
                ROW_DISP_TARGET => {
                    let mut st = self.state.borrow_mut();
                    st.selected_target = st.selected_target.cycle();
                }
                ROW_DISP_SIZE => {
                    let mut st = self.state.borrow_mut();
                    st.selected_squad_size = (st.selected_squad_size % MAX_SQUAD_DISPATCH) + 1;
                }
                ROW_DISP_PREVIEW => {}
                ROW_DISP_LAUNCH => {
                    action_dispatch_selected_mission(g, &self.state)?;
                }
                _ => {}
            },
            PAGE_ROSTER => {
                let sid = self.state.borrow().soldiers.get(row).map(|s| s.id);
                if let Some(sid) = sid {
                    self.state.borrow_mut().selected_soldier = Some(sid);
                    m.push(Page::new(PAGE_SOLDIER, "Soldier", self.build_soldier_rows(g.now_ms())));
                    return Ok(());
                }
            }
            PAGE_SOLDIER => {
                let sid = self.state.borrow().selected_soldier;
                if let Some(sid) = sid {
                    match row {
                        ROW_SOL_INFO => {}
                        ROW_SOL_CALL => action_call_street_backup(g, &self.state, Some(sid))?,
                        ROW_SOL_SEND_HOME => {
                            if dismiss_street_backup(g, &self.state, Some(sid), false) == 0 {
                                let _ = g.notify("They are not with you.");
                            }
                        }
                        ROW_SOL_BAIL => action_pay_bail(g, &self.state, sid)?,
                        ROW_SOL_REMOVE => action_remove_soldier(g, &self.state, sid)?,
                        _ => {}
                    }
                }
            }
            PAGE_MANAGERS => {
                let mut st = self.state.borrow_mut();
                if let Some(mgr) = st.managers.get_mut(row) {
                    mgr.order = mgr.order.cycle();
                    let note = format!("{} standing order -> {}", mgr.codename, mgr.order.label());
                    st.push_log(format!("[MGR] {}", note));
                    save_store(g, &st);
                    drop(st);
                    let _ = g.notify(&note);
                }
            }
            PAGE_OPS_LOG => {}
            _ => {}
        }

        self.refresh_current_page(g, m);
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, m: &mut Menu) {
        let now = g.now_ms();
        if now.saturating_sub(self.last_refresh_ms) >= MENU_REFRESH_MS {
            self.last_refresh_ms = now;
            self.refresh_current_page(g, m);
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Registration & Lifecycle
// -------------------------------------------------------------------------------------------------

#[cfg(not(test))]
fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(ModState::default()));
    {
        // `[mod]` settings (the launcher page writes them).
        let mut st = state.borrow_mut();
        if let Some(n) = m.setting_u64("max_backup") {
            st.max_backup = (n as usize).clamp(1, MAX_STREET_BACKUP);
        }
        if let Some(p) = m.setting_u64("mission_time_pct") {
            st.mission_time_pct = (p as u32).clamp(25, 1000);
        }
        if let Some(h) = m.setting_bool("hang_out") {
            st.hang_out = h;
        }
    }

    m.mod_menu(SyndicateMenu::new(Rc::clone(&state)));

    {
        let st = Rc::clone(&state);
        m.action("syndicate_scan", Chord::new(Key::O).alt(), move |g| {
            action_scan_nearby(g, &st, true)
        });
    }
    {
        let st = Rc::clone(&state);
        m.action("syndicate_backup", Chord::new(Key::I).alt(), move |g| {
            action_call_street_backup(g, &st, None)
        });
    }
    {
        let st = Rc::clone(&state);
        m.action("syndicate_dismiss", Chord::new(Key::U).alt(), move |g| {
            let n = dismiss_street_backup(g, &st, None, false);
            g.notify(&format!("Sent {n} soldier(s) home."))
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_start(move |g| {
            ensure_launcher_keybindings_seeded();
            load_store(g, &st);
            let tick_st = Rc::clone(&st);
            let id = g.every(TICK_INTERVAL_MS, move |g| on_tick(g, &tick_st));
            st.borrow_mut().tick_task = Some(id);
            viper::log!("crime-syndicate v{MOD_VERSION} started");
            Ok(())
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_unload(move |g| {
            if let Some(id) = st.borrow_mut().tick_task.take() {
                g.cancel(id);
            }
            dismiss_street_backup(g, &st, None, true);
            save_store(g, &st.borrow());
            viper::log!("crime-syndicate v{MOD_VERSION} unloaded cleanly");
            Ok(())
        });
    }
}

// -------------------------------------------------------------------------------------------------
// Host Unit Tests (`cargo test --lib --target aarch64-apple-darwin`)
// -------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_soldier(id: u32, combat: u8, stealth: u8, driving: u8, cut_pct: u8) -> Soldier {
        Soldier {
            id,
            codename: format!("Unit-{id}"),
            elite: combat >= 8,
            combat,
            stealth,
            driving,
            cut_pct,
            model_hash: 0x1234_5678,
            missions_done: 0,
            status: SoldierStatus::Available,
        }
    }

    #[test]
    fn rep_gated_crew_caps_and_manager_unlocks() {
        assert_eq!(max_soldiers_for_rep(0), 4);
        assert_eq!(max_soldiers_for_rep(99), 4);
        assert_eq!(max_soldiers_for_rep(100), 6);
        assert_eq!(max_soldiers_for_rep(250), 8);
        assert_eq!(max_soldiers_for_rep(500), 10);
        assert_eq!(max_soldiers_for_rep(800), 12);
        assert_eq!(max_soldiers_for_rep(5000), 12);

        assert_eq!(max_managers_for_rep(0), 0);
        assert_eq!(max_managers_for_rep(249), 0);
        assert_eq!(max_managers_for_rep(250), 1);
        assert_eq!(max_managers_for_rep(500), 2);
        assert_eq!(max_managers_for_rep(800), 3);

        // Recruit checks enforce Rep & caps.
        assert_eq!(
            check_can_recruit(Disposition::Uninterested, 999, 0, 0),
            Err(RecruitBlocked::Uninterested)
        );
        assert_eq!(
            check_can_recruit(Disposition::EliteSoldier, 100, 0, 0),
            Err(RecruitBlocked::NeedsRep(REP_ELITE_SOLDIER))
        );
        assert_eq!(check_can_recruit(Disposition::EliteSoldier, 150, 0, 0), Ok(()));
        assert_eq!(
            check_can_recruit(Disposition::OperationsManager, 249, 0, 0),
            Err(RecruitBlocked::NeedsRep(REP_MANAGER_UNLOCK))
        );
        assert_eq!(
            check_can_recruit(Disposition::OperationsManager, 250, 0, 0),
            Ok(())
        );
        assert_eq!(
            check_can_recruit(Disposition::OperationsManager, 250, 0, 1),
            Err(RecruitBlocked::ManagerRosterFull(1))
        );
        assert_eq!(
            check_can_recruit(Disposition::WillingSoldier, 0, 4, 0),
            Err(RecruitBlocked::SoldierRosterFull(4))
        );
    }

    #[test]
    fn deterministic_npc_disposition_and_stats() {
        let mut saw_willing = false;
        let mut saw_elite = false;
        let mut saw_mgr = false;
        let mut saw_uninterested = false;

        for i in 0..200u64 {
            let model = 0x2000_0000_0000_0000u64.wrapping_add(i.wrapping_mul(0xDEAD_BEEF));
            let p = roll_npc_prospect(model, i + 1, i % 4 == 0);
            assert!((1..=10).contains(&p.combat));
            assert!((1..=10).contains(&p.stealth));
            assert!((1..=10).contains(&p.driving));
            match p.disposition {
                Disposition::WillingSoldier => {
                    saw_willing = true;
                    assert!((10..=20).contains(&p.cut_pct));
                }
                Disposition::EliteSoldier => {
                    saw_elite = true;
                    assert!(p.combat >= 7);
                    assert!((18..=27).contains(&p.cut_pct));
                }
                Disposition::OperationsManager => {
                    saw_mgr = true;
                    assert!((10..=18).contains(&p.cut_pct));
                }
                Disposition::Uninterested => {
                    saw_uninterested = true;
                    assert_eq!(p.cut_pct, 0);
                }
            }
        }
        assert!(saw_willing && saw_elite && saw_mgr && saw_uninterested);

        // Identical inputs produce identical dossiers.
        let a = roll_npc_prospect(0xABCD_1234, 42, true);
        let b = roll_npc_prospect(0xABCD_1234, 42, true);
        assert_eq!(a, b);
    }

    #[test]
    fn squad_mission_payout_fence_and_cuts() {
        let s1 = sample_soldier(1, 9, 8, 8, 20);
        let s2 = sample_soldier(2, 8, 9, 7, 20);
        let squad = [&s1, &s2];

        // Find a seed that succeeds for JewelryHeist.
        let mut success_seed = None;
        for seed in 0..500u64 {
            let r = resolve_squad_mission(
                MissionKind::JewelryHeist,
                &squad,
                LethalityDirective::Balanced,
                FenceDirective::BlackMarketBroker,
                0,
                seed,
            );
            if r.succeeded {
                success_seed = Some(seed);
                break;
            }
        }
        let seed = success_seed.expect("should find a succeeding seed");

        let street = resolve_squad_mission(
            MissionKind::JewelryHeist,
            &squad,
            LethalityDirective::Balanced,
            FenceDirective::StreetFence,
            0,
            seed,
        );
        let broker = resolve_squad_mission(
            MissionKind::JewelryHeist,
            &squad,
            LethalityDirective::Balanced,
            FenceDirective::BlackMarketBroker,
            0,
            seed,
        );
        let collector = resolve_squad_mission(
            MissionKind::JewelryHeist,
            &squad,
            LethalityDirective::Balanced,
            FenceDirective::HighEndCollector,
            0,
            seed,
        );

        assert!(street.succeeded && broker.succeeded);
        assert_eq!(broker.total_cut_pct, 40);
        assert_eq!(broker.net_payout + broker.crew_cut, broker.fenced_gross);
        // Street Fence pays 80% of gross vs Broker's 100%.
        assert!(street.fenced_gross < broker.fenced_gross);
        if collector.succeeded {
            // High-End Collector pays 125% on Jewelry Heist!
            assert!(collector.fenced_gross > broker.fenced_gross);
        }

        // Cut cap: 5 soldiers with 25% cut each -> capped at 75%.
        let elites = [
            sample_soldier(1, 9, 9, 9, 25),
            sample_soldier(2, 9, 9, 9, 25),
            sample_soldier(3, 9, 9, 9, 25),
            sample_soldier(4, 9, 9, 9, 25),
            sample_soldier(5, 9, 9, 9, 25),
        ];
        let refs: Vec<&Soldier> = elites.iter().collect();
        let capped = resolve_squad_mission(
            MissionKind::ArmoredConvoyHit,
            &refs,
            LethalityDirective::Balanced,
            FenceDirective::BlackMarketBroker,
            16,
            seed,
        );
        if capped.succeeded {
            assert_eq!(capped.total_cut_pct, 75);
            assert!(capped.net_payout > 0);
        }
    }

    #[test]
    fn mission_failure_consequences_and_alignment_shifts() {
        // Alignment clamping & labels.
        assert_eq!(apply_alignment_shift(0, LethalityDirective::LowNonLethal.alignment_shift()), -8);
        assert_eq!(apply_alignment_shift(0, LethalityDirective::HighLethality.alignment_shift()), 10);
        assert_eq!(apply_alignment_shift(-95, -20), -100);
        assert_eq!(apply_alignment_shift(95, 20), 100);
        assert_eq!(alignment_label(-80), "Ghost Professional");
        assert_eq!(alignment_label(0), "Pragmatic");
        assert_eq!(alignment_label(80), "Apex Warlord");

        // Weak solo soldier on Armored Convoy -> verify failures produce Imprisoned and KIA.
        let rookie = sample_soldier(10, 2, 2, 2, 12);
        let squad = [&rookie];
        let mut saw_jailed = false;
        let mut saw_kia = false;
        for seed in 0..300u64 {
            let r = resolve_squad_mission(
                MissionKind::ArmoredConvoyHit,
                &squad,
                LethalityDirective::HighLethality,
                FenceDirective::HighEndCollector,
                0,
                seed,
            );
            if !r.succeeded {
                assert!(!r.casualties.is_empty());
                for (_, c) in &r.casualties {
                    match c {
                        CasualtyKind::Imprisoned { bail_cost } => {
                            assert!(*bail_cost >= 1_800);
                            saw_jailed = true;
                        }
                        CasualtyKind::Kia => saw_kia = true,
                    }
                }
            }
        }
        assert!(saw_jailed && saw_kia, "failures must produce both Imprisoned and KIA outcomes");
    }

    #[test]
    fn autonomous_manager_dispatch_and_cooldown() {
        let mut mgr = OperationsManager {
            id: 99,
            codename: String::from("Mgr Vance-10"),
            cut_pct: 12,
            order: ManagerOrder::Idle,
            last_dispatch_ms: 0,
            ops_managed: 0,
        };
        let soldiers = vec![
            sample_soldier(1, 6, 6, 6, 15),
            sample_soldier(2, 7, 5, 6, 15),
            Soldier {
                status: SoldierStatus::Imprisoned { bail_cost: 3_000 },
                ..sample_soldier(3, 8, 8, 8, 20)
            },
        ];

        // Idle manager does nothing.
        assert_eq!(plan_manager_dispatch(&mgr, &soldiers, 10_000), None);

        // Active standing order dispatches only Available soldiers (1 and 2, skips imprisoned 3).
        mgr.order = ManagerOrder::AutoRansomOps;
        let plan = plan_manager_dispatch(&mgr, &soldiers, 10_000).expect("should dispatch");
        assert_eq!(plan.0, MissionKind::VipRansomOp);
        assert_eq!(plan.1, vec![1, 2]);

        // Cooldown blocks immediate re-dispatch.
        mgr.last_dispatch_ms = 10_000;
        assert_eq!(plan_manager_dispatch(&mgr, &soldiers, 30_000), None);
        assert!(plan_manager_dispatch(&mgr, &soldiers, 10_000 + MANAGER_COOLDOWN_MS).is_some());
    }

    #[test]
    fn store_serialization_roundtrip_and_transient_reset() {
        let soldiers = vec![
            sample_soldier(1, 8, 7, 6, 18),
            Soldier {
                status: SoldierStatus::Imprisoned { bail_cost: 4_200 },
                ..sample_soldier(2, 5, 9, 8, 14)
            },
            Soldier {
                status: SoldierStatus::OnMission { return_at_ms: 99_999 },
                ..sample_soldier(3, 6, 6, 6, 12)
            },
        ];
        let enc = encode_soldiers(&soldiers);
        let dec = decode_soldiers(&enc);
        assert_eq!(dec.len(), 3);
        assert_eq!(dec[0].status, SoldierStatus::Available);
        assert_eq!(dec[1].status, SoldierStatus::Imprisoned { bail_cost: 4_200 });
        // Transient OnMission resets cleanly to Available on reload.
        assert_eq!(dec[2].status, SoldierStatus::Available);

        let managers = vec![OperationsManager {
            id: 7,
            codename: String::from("Mgr Mercer-22"),
            cut_pct: 14,
            order: ManagerOrder::AutoJewelryHeists,
            last_dispatch_ms: 1234,
            ops_managed: 5,
        }];
        let menc = encode_managers(&managers);
        let mdec = decode_managers(&menc);
        assert_eq!(mdec.len(), 1);
        assert_eq!(mdec[0].order, ManagerOrder::AutoJewelryHeists);
        assert_eq!(mdec[0].ops_managed, 5);
    }

    #[test]
    fn toml_keybind_seeding_preserves_user_rebinds() {
        let seeded = seed_missing_keybindings_toml("").expect("should seed empty toml");
        let (cfg, _) = Config::parse(&seeded);
        assert_eq!(cfg.get("keys.syndicate_scan"), Some(DEFAULT_KEY_SYNDICATE_SCAN));

        // Second pass is a no-op.
        assert_eq!(seed_missing_keybindings_toml(&seeded), None);

        // User rebind is preserved.
        let custom = "[keys]\nsyndicate_scan = \"Ctrl+O\"\n[mod]\nfoo = \"bar\"\n";
        let filled = seed_missing_keybindings_toml(custom).expect("adds the missing keys");
        let (cfg, _) = Config::parse(&filled);
        assert_eq!(cfg.get("keys.syndicate_scan"), Some("Ctrl+O"));
        assert_eq!(cfg.get("keys.syndicate_backup"), Some(DEFAULT_KEY_SYNDICATE_BACKUP));
    }
}
