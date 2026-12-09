//! Kidnap & Ransom (`viper_kidnap_ransom` v0.1.0) for GTA VI (VIper).
//!
//! Threaten nearby NPCs into your car, pull off backseat carjacking ambushes,
//! hold captives at your safehouse for a growing ransom while police heat builds,
//! and run dynamic ransom handoffs with jewelry/drug bag bonuses and bodyguard
//! or cartel ambushes.
//!
//! ## Default Hotkeys (rebindable in VIper Launcher -> Key Bindings or `mods/viper_kidnap_ransom.toml`)
//! - **Mod Menu (`menu`)**: auto-assigned a free `F5`–`F12` key via `m.mod_menu(...)`
//! - **`kidnap_npc`**: `Alt+T` (auto-seeded into `mods/viper_kidnap_ransom.toml` `[keys]`)
//! - **`backseat_ambush`**: `Alt+B` (auto-seeded into `mods/viper_kidnap_ransom.toml` `[keys]`)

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
    Blip, BlipType, DrivingStyle, Error, Flow, Gait, Game, Model, Ped, RelationshipGroup, Result,
    ScriptHandle, Seat, TaskId, Vec3, Weapon,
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

const MOD_VERSION: &str = "0.1.0";

// Default `[keys]` seeded into `mods/viper_kidnap_ransom.toml`.
const DEFAULT_KEY_KIDNAP_NPC: &str = "Alt+T";
const DEFAULT_KEY_BACKSEAT_AMBUSH: &str = "Alt+B";

// Store keys (`g.store()`).
const KEY_CROWD_WITNESS_HEAT: &str = "kidnap_ransom.crowd_witness_heat";
const KEY_AMBUSH_RISK: &str = "kidnap_ransom.ambush_risk";

// Menu layout constants.
const PAGE_MAIN: u32 = 0;

const ROW_STATUS: usize = 0;
const ROW_KIDNAP: usize = 1;
const ROW_BACKSEAT: usize = 2;
const ROW_DEMAND_RANSOM: usize = 3;
const ROW_HOLD_SAFEHOUSE: usize = 4;
const ROW_ACCEPT_OR_RELEASE: usize = 5;
const ROW_CROWD_HEAT: usize = 6;
const ROW_AMBUSH_RISK: usize = 7;

// Gameplay radii & timing constants.
const KIDNAP_RANGE_M: f32 = 6.0;
const VEHICLE_SEARCH_RANGE_M: f32 = 16.0;
const WITNESS_RADIUS_M: f32 = 25.0;
const CROWD_WANTED_THRESHOLD: usize = 3;
const BACKSEAT_CAR_RANGE_M: f32 = 8.0;
const BACKSEAT_DRIVER_LURE_RANGE_M: f32 = 35.0;
const BACKSEAT_LURE_DELAY_MS: u64 = 4_000;
const BACKSEAT_ARRIVAL_RADIUS_M: f32 = 18.0;
const BACKSEAT_DRIVE_SPEED_MPS: f32 = 22.0;

const HANDOFF_MIN_DIST_M: f32 = 250.0;
const HANDOFF_MAX_DIST_M: f32 = 500.0;
const HANDOFF_WAYPOINT_MIN_DIST_M: f32 = 60.0;
const HANDOFF_SPAWN_RADIUS_M: f32 = 75.0;
const HANDOFF_TRIGGER_RADIUS_M: f32 = 18.0;
const HANDOFF_CAPTIVE_PRESENT_RADIUS_M: f32 = 30.0;
const HANDOFF_PEACEFUL_CLEANUP_MS: u64 = 15_000;
const GUARD_AMMO: u32 = 240;

const TICK_INTERVAL_MS: u64 = 500;
const MENU_REFRESH_MS: u64 = 400;
const MS_PER_MINUTE: u64 = 60_000;

// Verified GTA VI 1.0.2.1 protagonist model hashes (`player_story000_01` = Jason, `player_story000_00` = Lucia).
const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

// Verified GTA VI 1.0.2.1 script native hashes.
const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;
const NATIVE_IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
const NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;

const REL_HATE: u32 = 5;

const HATES_PLAYER_GROUP: RelationshipGroup = RelationshipGroup::from_name("HATES_PLAYER");

/// Verified GTA VI 1.0.2.1 law enforcement & security human ped model hashes
/// (these NPCs resist kidnapping and fight back).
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

/// Verified GTA VI 1.0.2.1 human fallback models for spawned contacts/guards/drivers
/// when no ambient human ped models are loaded nearby.
const VERIFIED_HUMAN_FALLBACK_MODELS: &[u64] = &[
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
];

// -------------------------------------------------------------------------------------------------
// Pure-Rust Domain Types, Rules & Math (Host Unit-Tested)
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmbushRisk {
    Normal,
    High,
    Off,
}

impl AmbushRisk {
    fn from_u64(v: u64) -> Self {
        match v {
            1 => Self::High,
            2 => Self::Off,
            _ => Self::Normal,
        }
    }

    fn to_u64(self) -> u64 {
        match self {
            Self::Normal => 0,
            Self::High => 1,
            Self::Off => 2,
        }
    }

    fn cycle(self) -> Self {
        match self {
            Self::Normal => Self::High,
            Self::High => Self::Off,
            Self::Off => Self::Normal,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::High => "High",
            Self::Off => "Off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct KidnapConfig {
    crowd_witness_heat: bool,
    ambush_risk: AmbushRisk,
}

impl Default for KidnapConfig {
    fn default() -> Self {
        Self {
            crowd_witness_heat: true,
            ambush_risk: AmbushRisk::Normal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NpcArchetype {
    WealthyVip,
    CartelTrafficker,
    Civilian,
}

impl NpcArchetype {
    fn label(self) -> &'static str {
        match self {
            Self::WealthyVip => "Wealthy VIP",
            Self::CartelTrafficker => "Cartel Trafficker",
            Self::Civilian => "Civilian",
        }
    }

    fn bonus_loot_kind(self) -> BonusLootKind {
        match self {
            Self::WealthyVip => BonusLootKind::JewelryBag,
            Self::CartelTrafficker => BonusLootKind::DrugBag,
            Self::Civilian => BonusLootKind::PersonalValuables,
        }
    }

    /// Ransom growth per minute while held at a safehouse ($500–$1,500/min).
    fn safehouse_growth_per_min(self) -> u32 {
        match self {
            Self::WealthyVip => 1_500,
            Self::CartelTrafficker => 1_000,
            Self::Civilian => 500,
        }
    }

    /// Police heat percentage gained per minute while holding captive at a safehouse.
    fn safehouse_heat_per_min(self) -> u32 {
        match self {
            Self::WealthyVip => 25,
            Self::CartelTrafficker => 20,
            Self::Civilian => 15,
        }
    }

    /// Number of additional armed guards/bodyguards accompanying the handoff contact.
    fn handoff_guard_count(self) -> usize {
        match self {
            Self::WealthyVip => 3,
            Self::CartelTrafficker => 3,
            Self::Civilian => 1,
        }
    }

    /// Ambush percentage (0..=100) when bringing the captive alive to the handoff.
    fn ambush_chance_pct(self, risk: AmbushRisk) -> u8 {
        match risk {
            AmbushRisk::Off => 0,
            AmbushRisk::Normal => match self {
                Self::WealthyVip => 35,
                Self::CartelTrafficker => 45,
                Self::Civilian => 10,
            },
            AmbushRisk::High => match self {
                Self::WealthyVip => 60,
                Self::CartelTrafficker => 70,
                Self::Civilian => 25,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BonusLootKind {
    JewelryBag,
    DrugBag,
    PersonalValuables,
}

impl BonusLootKind {
    fn label(self) -> &'static str {
        match self {
            Self::JewelryBag => "Jewelry Bag",
            Self::DrugBag => "Drug Bag",
            Self::PersonalValuables => "Watch & Pocket Cash",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CaptiveProfile {
    archetype: NpcArchetype,
    base_ransom: u32,
    bonus_kind: BonusLootKind,
    bonus_value: u32,
    beg_offer: u32,
}

/// Deterministic 64-bit hash mixer (splitmix64 finalizer).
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

/// Deterministically classifies an NPC into Wealthy VIP, Cartel/Drug Trafficker, or Civilian
/// based on ped model hash and context (in/near vehicle, interior).
fn classify_npc(model_hash: u64, near_vehicle: bool, in_interior: bool) -> CaptiveProfile {
    let h1 = mix64(model_hash ^ 0x517C_C1B7_2722_0A95);
    let h2 = mix64(model_hash.wrapping_add(0x9E37_79B9_7F4A_7C15));

    // Bucket 0..100 with slight context bias:
    // - In an interior: slightly higher chance of Wealthy VIP / Cartel
    // - Near a vehicle: balanced mix
    let mut bucket = (h1 % 100) as u32;
    if in_interior && bucket >= 45 && bucket < 55 {
        bucket = 20; // nudge toward Wealthy VIP
    } else if near_vehicle && bucket >= 55 && bucket < 63 {
        bucket = 40; // nudge toward Cartel Trafficker
    }

    let archetype = if bucket < 28 {
        NpcArchetype::WealthyVip
    } else if bucket < 55 {
        NpcArchetype::CartelTrafficker
    } else {
        NpcArchetype::Civilian
    };

    let base_ransom = match archetype {
        // $8,000 ..= $25,000 in $100 steps (171 values)
        NpcArchetype::WealthyVip => 8_000 + (((h2 & 0xFFFF) as u32 % 171) * 100),
        // $5,000 ..= $16,000 in $100 steps (111 values)
        NpcArchetype::CartelTrafficker => 5_000 + (((h2 & 0xFFFF) as u32 % 111) * 100),
        // $350 ..= $2,200 in $50 steps (38 values)
        NpcArchetype::Civilian => 350 + (((h2 & 0xFFFF) as u32 % 38) * 50),
    };

    let bonus_kind = archetype.bonus_loot_kind();
    let bonus_value = match bonus_kind {
        // $2,500 ..= $6,000 in $100 steps
        BonusLootKind::JewelryBag => 2_500 + ((((h2 >> 16) & 0xFFFF) as u32 % 36) * 100),
        // $2,000 ..= $5,000 in $100 steps
        BonusLootKind::DrugBag => 2_000 + ((((h2 >> 16) & 0xFFFF) as u32 % 31) * 100),
        // $150 ..= $600 in $25 steps
        BonusLootKind::PersonalValuables => 150 + ((((h2 >> 16) & 0xFFFF) as u32 % 19) * 25),
    };

    let beg_offer = match archetype {
        // $120 ..= $750
        NpcArchetype::Civilian => 120 + ((((h2 >> 32) & 0xFFFF) as u32 % 64) * 10),
        // Wealthy/Cartel carry pocket valuables if you decide to shake them down and release
        NpcArchetype::WealthyVip => 450 + ((((h2 >> 32) & 0xFFFF) as u32 % 56) * 10),
        NpcArchetype::CartelTrafficker => 300 + ((((h2 >> 32) & 0xFFFF) as u32 % 46) * 10),
    };

    CaptiveProfile {
        archetype,
        base_ransom,
        bonus_kind,
        bonus_value,
        beg_offer,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResistanceOutcome {
    Complies,
    FightsBackArmed,
    FightsBackLeo,
}

fn evaluate_target_resistance(
    is_armed: bool,
    model_hash: u64,
    is_hostile: bool,
) -> ResistanceOutcome {
    if is_leo_or_security_model(model_hash) {
        ResistanceOutcome::FightsBackLeo
    } else if is_armed || is_hostile {
        ResistanceOutcome::FightsBackArmed
    } else {
        ResistanceOutcome::Complies
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CrowdWitnessResult {
    witnesses_panic: bool,
    raise_wanted_to: Option<u32>,
}

fn evaluate_crowd_witness_heat(
    witness_count: usize,
    crowd_witness_heat_enabled: bool,
    current_wanted: u32,
) -> CrowdWitnessResult {
    if !crowd_witness_heat_enabled || witness_count == 0 {
        return CrowdWitnessResult {
            witnesses_panic: false,
            raise_wanted_to: None,
        };
    }
    let raise_wanted_to = if witness_count >= CROWD_WANTED_THRESHOLD && current_wanted == 0 {
        Some(1)
    } else {
        None
    };
    CrowdWitnessResult {
        witnesses_panic: true,
        raise_wanted_to,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SafehouseProgress {
    current_ransom: u32,
    max_ransom: u32,
    heat_pct: u32,
    target_wanted_stars: u32,
}

/// Computes grown ransom (capped at 2.5x `base_ransom`) and police search heat escalation
/// for a captive held at a safehouse for `elapsed_ms`.
fn evaluate_safehouse_hold(
    base_ransom: u32,
    archetype: NpcArchetype,
    elapsed_ms: u64,
) -> SafehouseProgress {
    let max_ransom = (base_ransom as u64 * 5 / 2) as u32;
    let growth_per_min = archetype.safehouse_growth_per_min() as u64;
    let added = (elapsed_ms.saturating_mul(growth_per_min) / MS_PER_MINUTE) as u32;
    let current_ransom = base_ransom.saturating_add(added).min(max_ransom);

    let heat_per_min = archetype.safehouse_heat_per_min() as u64;
    let heat_pct = (elapsed_ms.saturating_mul(heat_per_min) / MS_PER_MINUTE).min(250) as u32;

    let target_wanted_stars = if heat_pct >= 200 {
        3
    } else if heat_pct >= 150 {
        2
    } else if heat_pct >= 100 {
        1
    } else {
        0
    };

    SafehouseProgress {
        current_ransom,
        max_ransom,
        heat_pct,
        target_wanted_stars,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandoffOutcome {
    PeacefulExchange,
    AmbushedWithCaptive,
    DoubleCrossAmbushNoCaptive,
    DoubleCrossAmbushCaptiveDead,
}

impl HandoffOutcome {
    fn is_ambush(self) -> bool {
        !matches!(self, Self::PeacefulExchange)
    }
}

/// Evaluates whether a ransom handoff plays out peacefully or turns into a gunfight.
/// - Dead captive or arriving without captive ALWAYS triggers a double-cross ambush.
/// - Alive & present captive uses archetype + `AmbushRisk` roll (`roll_0_to_99` in `0..100`).
fn evaluate_handoff_outcome(
    captive_alive: bool,
    captive_present: bool,
    archetype: NpcArchetype,
    ambush_risk: AmbushRisk,
    roll_0_to_99: u8,
) -> HandoffOutcome {
    if !captive_alive {
        return HandoffOutcome::DoubleCrossAmbushCaptiveDead;
    }
    if !captive_present {
        return HandoffOutcome::DoubleCrossAmbushNoCaptive;
    }
    let chance = archetype.ambush_chance_pct(ambush_risk);
    if (roll_0_to_99 % 100) < chance {
        HandoffOutcome::AmbushedWithCaptive
    } else {
        HandoffOutcome::PeacefulExchange
    }
}

/// Seeds missing `[keys]` entries (`kidnap_npc = "Alt+T"`, `backseat_ambush = "Alt+B"`)
/// into `mods/viper_kidnap_ransom.toml`. Never overwrites existing user bindings or `[mod]` settings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;
    if cfg.get("keys.kidnap_npc").is_none() {
        cfg.set("keys.kidnap_npc", DEFAULT_KEY_KIDNAP_NPC);
        changed = true;
    }
    if cfg.get("keys.backseat_ambush").is_none() {
        cfg.set("keys.backseat_ambush", DEFAULT_KEY_BACKSEAT_AMBUSH);
        changed = true;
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
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_kidnap_ransom.toml");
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
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_kidnap_ransom.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Runtime State
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum CaptiveMode {
    /// Captive is complying and either entering/riding in a vehicle or following on foot.
    InTransit {
        assigned_vehicle: Option<ScriptHandle>,
        assigned_seat: Option<Seat>,
        last_task_ms: u64,
    },
    /// Captive is secured at a safehouse/anchor spot; ransom grows & police heat rises.
    HeldAtSafehouse {
        anchor: Vec3,
        held_since_ms: u64,
        last_warn_heat: u32,
        last_stars_triggered: u32,
    },
    /// Captive died — retained so a double-cross ransom handoff can still be attempted!
    Dead,
}

struct ActiveCaptive {
    handle: ScriptHandle,
    profile: CaptiveProfile,
    current_ransom: u32,
    mode: CaptiveMode,
    blip: Option<Blip>,
    safehouse_blip: Option<Blip>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BackseatPhase {
    Hiding {
        vehicle: ScriptHandle,
        seat: Seat,
        started_ms: u64,
        lured_driver: Option<ScriptHandle>,
        spawned_driver: bool,
    },
    HoldingDriver {
        vehicle: ScriptHandle,
        driver: ScriptHandle,
        spawned_driver: bool,
        dest: Vec3,
        last_drive_cmd_ms: u64,
    },
}

struct HandoffMission {
    drop_pos: Vec3,
    drop_blip: Option<Blip>,
    phase: HandoffPhase,
    crew: Vec<ScriptHandle>,
    crew_blips: Vec<Blip>,
    ransom_payout: u32,
    bonus_kind: BonusLootKind,
    bonus_value: u32,
    archetype: NpcArchetype,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandoffPhase {
    EnRoute,
    CrewSpawned,
    AmbushActive,
    PeacefulComplete { completed_ms: u64 },
}

#[derive(Default)]
struct ModState {
    config: KidnapConfig,
    captive: Option<ActiveCaptive>,
    backseat: Option<BackseatPhase>,
    handoff: Option<HandoffMission>,
    tick_task: Option<TaskId>,
    total_ransoms_collected: u32,
    total_earned: u64,
    last_player_pos: Vec3,
}

// -------------------------------------------------------------------------------------------------
// Verified GTA VI Native & Geometry Helpers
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

fn relationship_between_peds(g: &Game<'_>, ped1: ScriptHandle, ped2: ScriptHandle) -> u32 {
    let mut a = Args::new();
    a.handle(ped1).handle(ped2);
    // SAFETY: verified GTA VI 1.0.2.1 native `(Handle, Handle) -> u32`.
    unsafe { g.call_by_hash(NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS, &a, 1) }
        .map(|r| r.u32())
        .unwrap_or(3)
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
    if let Some(z) = engine::ground_z(Vec3::new(x, y, fallback_z + 60.0)) {
        return z + 0.5;
    }
    if let Ok(Some(hit)) = g.raycast(
        Vec3::new(x, y, fallback_z + 100.0),
        Vec3::new(x, y, fallback_z - 100.0),
        Hits::MAP,
        None,
    ) {
        return hit.position.z + 0.5;
    }
    if let Some(z) = engine::terrain_height(x, y) {
        return z + 0.5;
    }
    fallback_z
}

fn approx_sin(mut x: f32) -> f32 {
    for _ in 0..64 {
        if x > core::f32::consts::PI {
            x -= core::f32::consts::TAU;
        } else if x < -core::f32::consts::PI {
            x += core::f32::consts::TAU;
        } else {
            break;
        }
    }
    let s = if x < 0.0 { -1.0 } else { 1.0 };
    let a = if x < 0.0 { -x } else { x };
    let p = a * (core::f32::consts::PI - a);
    s * 16.0 * p / (5.0 * core::f32::consts::PI * core::f32::consts::PI - 4.0 * p)
}

fn approx_cos(x: f32) -> f32 {
    approx_sin(x + core::f32::consts::FRAC_PI_2)
}

fn pick_guard_weapon(g: &Game<'_>, archetype: NpcArchetype, idx: usize) -> Option<Weapon> {
    let weapons = g.weapons();
    let preferred_group = match (archetype, idx % 2) {
        (NpcArchetype::CartelTrafficker, 0) => "Rifle",
        (NpcArchetype::CartelTrafficker, _) => "SMG",
        (NpcArchetype::WealthyVip, 0) => "SMG",
        _ => "Pistol",
    };
    weapons
        .iter()
        .find(|w| w.group == preferred_group)
        .or_else(|| weapons.iter().find(|w| w.group == "Pistol"))
        .or_else(|| weapons.first())
        .map(|w| w.weapon)
}

fn pick_human_spawn_model(g: &Game<'_>, near: Vec3, idx: usize) -> Model {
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

fn find_free_passenger_seat(veh: &viper::Vehicle<'_>) -> Option<Seat> {
    let seats = veh.passenger_seats().ok()?;
    for i in 0..seats.min(14) as u8 {
        let s = Seat::Passenger(i);
        if veh.is_seat_free(s).unwrap_or(false) {
            return Some(s);
        }
    }
    None
}

fn find_rear_seat(veh: &viper::Vehicle<'_>) -> Option<Seat> {
    let seats = veh.passenger_seats().ok()?;
    // Prefer rear seats (Passenger(1) = rear-left, Passenger(2) = rear-right) before front passenger.
    for idx in [1u8, 2u8, 0u8] {
        if (idx as u32) < seats {
            let s = Seat::Passenger(idx);
            if veh.is_seat_free(s).unwrap_or(false) {
                return Some(s);
            }
        }
    }
    None
}

// -------------------------------------------------------------------------------------------------
// Store Persistence
// -------------------------------------------------------------------------------------------------

fn load_config(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    let store = g.store();
    let mut st = state.borrow_mut();
    if let Some(v) = store.get_bool(KEY_CROWD_WITNESS_HEAT) {
        st.config.crowd_witness_heat = v;
    }
    if let Some(v) = store.get_i64(KEY_AMBUSH_RISK) {
        st.config.ambush_risk = AmbushRisk::from_u64(v.max(0) as u64);
    }
}

fn save_config(g: &Game<'_>, cfg: KidnapConfig) {
    let store = g.store();
    let _ = store.set(KEY_CROWD_WITNESS_HEAT, cfg.crowd_witness_heat);
    let _ = store.set(KEY_AMBUSH_RISK, cfg.ambush_risk.to_u64());
    let _ = store.save();
}

// -------------------------------------------------------------------------------------------------
// Cleanup Helpers
// -------------------------------------------------------------------------------------------------

fn clear_captive_blips(g: &Game<'_>, cap: &mut ActiveCaptive) {
    if let Some(b) = cap.blip.take() {
        let _ = g.remove_blip(b);
    }
    if let Some(b) = cap.safehouse_blip.take() {
        let _ = g.remove_blip(b);
    }
}

fn cleanup_handoff(g: &Game<'_>, handoff: &mut HandoffMission, delete_crew: bool) {
    if let Some(b) = handoff.drop_blip.take() {
        let _ = g.remove_blip(b);
    }
    for b in handoff.crew_blips.drain(..) {
        let _ = g.remove_blip(b);
    }
    for h in handoff.crew.drain(..) {
        if let Some(ped) = g.ped_from_handle(h) {
            if delete_crew {
                let _ = ped.entity().delete();
            } else if is_ped_living(&ped) {
                let _ = ped.clear_tasks();
                let _ = ped.wander();
            }
        }
    }
}

fn cleanup_backseat(g: &Game<'_>, backseat: &mut Option<BackseatPhase>, delete_spawned: bool) {
    if let Some(phase) = backseat.take() {
        match phase {
            BackseatPhase::Hiding {
                lured_driver: Some(dh),
                spawned_driver,
                ..
            }
            | BackseatPhase::HoldingDriver {
                driver: dh,
                spawned_driver,
                ..
            } => {
                if let Some(ped) = g.ped_from_handle(dh) {
                    if delete_spawned && spawned_driver {
                        let _ = ped.entity().delete();
                    } else if is_ped_living(&ped) {
                        let _ = ped.clear_tasks();
                        let _ = ped.wander();
                    }
                }
            }
            _ => {}
        }
    }
}

fn cleanup_all(g: &Game<'_>, state: &Rc<RefCell<ModState>>, delete_spawned: bool) {
    let mut st = state.borrow_mut();
    if let Some(mut cap) = st.captive.take() {
        clear_captive_blips(g, &mut cap);
        if let Some(ped) = g.ped_from_handle(cap.handle) {
            if is_ped_living(&ped) {
                let _ = ped.clear_tasks();
                let _ = ped.wander();
            }
        }
    }
    if let Some(mut ho) = st.handoff.take() {
        cleanup_handoff(g, &mut ho, delete_spawned);
    }
    cleanup_backseat(g, &mut st.backseat, delete_spawned);
}

// -------------------------------------------------------------------------------------------------
// Core Gameplay Actions
// -------------------------------------------------------------------------------------------------

/// Threaten & kidnap the nearest eligible living human NPC within 6m.
fn action_kidnap_npc(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let me_h = me.handle()?;
    let sec_h = secondary_player_ped_handle(g);

    // Prevent overwriting an active live captive without releasing them first.
    {
        let st = state.borrow();
        if let Some(cap) = &st.captive {
            if !matches!(cap.mode, CaptiveMode::Dead) {
                return g.notify("You already have a captive! Demand ransom, hold at safehouse, or release them first.");
            }
        }
    }

    // Find closest eligible living human ped within 6m.
    let mut best: Option<(f32, Ped<'_>)> = None;
    for ped in g.peds_near(me_pos, KIDNAP_RANGE_M) {
        let Ok(ph) = ped.handle() else { continue };
        if ph == me_h || is_partner_ped(&ped, sec_h) {
            continue;
        }
        if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
            continue;
        }
        let Ok(pos) = ped.position() else { continue };
        let d = me_pos.distance(pos);
        if d <= KIDNAP_RANGE_M && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
            best = Some((d, ped));
        }
    }

    let Some((_, target)) = best else {
        return g.notify("No nearby NPC within 6m to threaten.");
    };

    let target_h = target.handle()?;
    let target_model = target.model().map(|m| m.hash()).unwrap_or(0);
    let target_armed = target.is_armed().unwrap_or(false);
    let target_hostile = relationship_between_peds(g, target_h, me_h) == REL_HATE;

    // 1. Check armed / LEO / security resistance.
    match evaluate_target_resistance(target_armed, target_model, target_hostile) {
        ResistanceOutcome::FightsBackLeo => {
            let _ = target.clear_tasks();
            let _ = target.fight(&me);
            let _ = g.subtitle("Target is law enforcement / security and is fighting back!", 3500);
            return Ok(());
        }
        ResistanceOutcome::FightsBackArmed => {
            let _ = target.clear_tasks();
            let _ = target.fight(&me);
            let _ = g.subtitle("Target is armed and fighting back!", 3500);
            return Ok(());
        }
        ResistanceOutcome::Complies => {}
    }

    // 2. Evaluate crowd witnesses within 25m.
    let cfg = state.borrow().config;
    let mut witnesses: Vec<Ped<'_>> = Vec::new();
    for ped in g.peds_near(me_pos, WITNESS_RADIUS_M) {
        let Ok(ph) = ped.handle() else { continue };
        if ph == me_h || ph == target_h || is_partner_ped(&ped, sec_h) {
            continue;
        }
        if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
            continue;
        }
        witnesses.push(ped);
    }

    let current_wanted = me.wanted_level().unwrap_or(0);
    let crowd_res = evaluate_crowd_witness_heat(witnesses.len(), cfg.crowd_witness_heat, current_wanted);
    if crowd_res.witnesses_panic {
        for w in witnesses.iter().take(12) {
            let _ = w.flee_from(&me.entity());
        }
    }
    if let Some(stars) = crowd_res.raise_wanted_to {
        let _ = me.set_wanted_level(stars);
    }

    // 3. Classify NPC archetype & ransom profile.
    let near_vehicle = target.vehicle().ok().flatten().is_some()
        || g.nearest_vehicle(VEHICLE_SEARCH_RANGE_M).is_ok();
    let in_interior = target.entity().interior().ok().flatten().is_some();
    let profile = classify_npc(target_model, near_vehicle, in_interior);

    // 4. Find vehicle & free passenger seat to put captive into.
    let target_veh = me
        .vehicle()
        .ok()
        .flatten()
        .or_else(|| g.nearest_vehicle(VEHICLE_SEARCH_RANGE_M).ok());

    let mut assigned_vehicle = None;
    let mut assigned_seat = None;
    let _ = target.clear_tasks();

    if let Some(veh) = target_veh {
        if let Some(seat) = find_free_passenger_seat(&veh) {
            assigned_vehicle = veh.handle().ok();
            assigned_seat = Some(seat);
            let dist_to_veh = target
                .position()
                .ok()
                .and_then(|tp| veh.position().ok().map(|vp| tp.distance(vp)))
                .unwrap_or(99.0);
            if dist_to_veh <= 4.5 {
                let _ = target.put_in_vehicle(&veh, seat);
            } else {
                let _ = target.enter_vehicle(&veh, seat, Gait::Run, Some(10_000));
            }
        }
    }

    if assigned_vehicle.is_none() {
        // Follow player closely on foot until they reach a vehicle.
        let _ = target.follow(&me.entity(), Vec3::new(0.0, -1.6, 0.0), Gait::Run, Some(60_000));
    }

    // 5. Add tracking blip & store captive state.
    let blip = g.add_blip_on_ped(BlipType::LOCATION, &target).ok();
    if let Some(b) = blip {
        let _ = g.set_blip_style(b, BlipType::BLUE, true);
        let _ = g.set_blip_name(b, "Captive");
    }

    let now = g.now_ms();
    {
        let mut st = state.borrow_mut();
        if let Some(mut old) = st.captive.take() {
            clear_captive_blips(g, &mut old);
        }
        st.captive = Some(ActiveCaptive {
            handle: target_h,
            profile,
            current_ransom: profile.base_ransom,
            mode: CaptiveMode::InTransit {
                assigned_vehicle,
                assigned_seat,
                last_task_ms: now,
            },
            blip,
            safehouse_blip: None,
        });
    }

    let crowd_note = if crowd_res.raise_wanted_to.is_some() {
        format!(" ({} witnesses called cops!)", witnesses.len())
    } else if crowd_res.witnesses_panic {
        format!(" ({} witnesses fled)", witnesses.len())
    } else {
        String::new()
    };

    let msg = match profile.archetype {
        NpcArchetype::Civilian => format!(
            "Kidnapped {}! Ransom: ${} (or Accept Begging: ${}){}",
            profile.archetype.label(),
            profile.base_ransom,
            profile.beg_offer,
            crowd_note
        ),
        _ => format!(
            "Kidnapped {}! Est. Ransom: ${} + {} (${}){}",
            profile.archetype.label(),
            profile.base_ransom,
            profile.bonus_kind.label(),
            profile.bonus_value,
            crowd_note
        ),
    };
    let _ = g.subtitle(&msg, 5000);
    viper::log!("kidnap-ransom: {}", msg);
    Ok(())
}

/// Backseat Ambush (`Alt+B`): slip into a parked car's rear seat, wait for/lure a driver,
/// and hold them at gunpoint to drive to your map waypoint.
fn action_backseat_ambush(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let now = g.now_ms();

    // If already in a backseat ambush:
    let existing = state.borrow().backseat;
    if let Some(phase) = existing {
        match phase {
            BackseatPhase::Hiding { .. } => {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                let _ = me.leave_any_vehicle(0, false);
                return g.notify("Cancelled backseat ambush.");
            }
            BackseatPhase::HoldingDriver {
                vehicle,
                driver,
                spawned_driver,
                ..
            } => {
                // Re-route driver to updated map waypoint!
                if let (Some(veh), Some(drv)) =
                    (g.vehicle_from_handle(vehicle), g.ped_from_handle(driver))
                {
                    let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
                    let _ = drv.drive_to(
                        &veh,
                        dest,
                        BACKSEAT_DRIVE_SPEED_MPS,
                        DrivingStyle::NORMAL,
                        BACKSEAT_ARRIVAL_RADIUS_M,
                    );
                    state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                        vehicle,
                        driver,
                        spawned_driver,
                        dest,
                        last_drive_cmd_ms: now,
                    });
                    let _ = g.subtitle("Re-routed driver at gunpoint to your waypoint!", 3500);
                    return Ok(());
                } else {
                    let mut st = state.borrow_mut();
                    cleanup_backseat(g, &mut st.backseat, true);
                    return g.notify("Backseat ambush ended.");
                }
            }
        }
    }

    // Find nearest parked/slow vehicle within 8m with a free rear/passenger seat and no active driver.
    let veh = g
        .nearest_vehicle(BACKSEAT_CAR_RANGE_M)
        .map_err(|_| Error::NotFound);
    let Ok(veh) = veh else {
        return g.notify("No parked vehicle within 8m for Backseat Ambush.");
    };

    if veh.speed().unwrap_or(0.0) > 2.5 {
        return g.notify("Target vehicle is moving too fast — find a parked car.");
    }

    let Some(rear_seat) = find_rear_seat(&veh) else {
        return g.notify("This vehicle has no free passenger/backseat.");
    };

    let veh_h = veh.handle()?;
    let existing_driver = veh.driver().ok().flatten();

    // Slip player into the rear seat!
    me.put_in_vehicle(&veh, rear_seat)?;

    if let Some(drv) = existing_driver {
        let drv_h = drv.handle()?;
        let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
        let _ = drv.drive_to(
            &veh,
            dest,
            BACKSEAT_DRIVE_SPEED_MPS,
            DrivingStyle::NORMAL,
            BACKSEAT_ARRIVAL_RADIUS_M,
        );
        state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
            vehicle: veh_h,
            driver: drv_h,
            spawned_driver: false,
            dest,
            last_drive_cmd_ms: now,
        });
        let _ = g.subtitle("Slipped into backseat! Holding driver at gunpoint — driving to waypoint!", 4500);
    } else {
        state.borrow_mut().backseat = Some(BackseatPhase::Hiding {
            vehicle: veh_h,
            seat: rear_seat,
            started_ms: now,
            lured_driver: None,
            spawned_driver: false,
        });
        let _ = g.subtitle("Hiding in backseat... Waiting for driver. Set a map waypoint!", 4500);
    }
    Ok(())
}

fn resolve_backseat_destination(g: &Game<'_>, from: Vec3, heading: f32) -> Vec3 {
    if let Some((wx, wy)) = g.waypoint() {
        let wz = resolve_ground_z(g, wx, wy, from.z);
        return Vec3::new(wx, wy, wz);
    }
    // Default destination 350m ahead if no waypoint is placed.
    let dx = -approx_sin(heading) * 350.0;
    let dy = approx_cos(heading) * 350.0;
    let tx = from.x + dx;
    let ty = from.y + dy;
    let tz = resolve_ground_z(g, tx, ty, from.z);
    Vec3::new(tx, ty, tz)
}

/// Toggle holding the active captive at the current location / safehouse.
fn action_hold_at_safehouse(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let now = g.now_ms();

    let mut st = state.borrow_mut();
    let Some(cap) = st.captive.as_mut() else {
        return g.notify("No active captive to hold at a safehouse.");
    };

    if matches!(cap.mode, CaptiveMode::Dead) {
        return g.notify("Your captive is dead — you cannot hold them at a safehouse.");
    }

    let Some(ped) = g.ped_from_handle(cap.handle) else {
        cap.mode = CaptiveMode::Dead;
        return g.notify("Captive is gone.");
    };
    if !is_ped_living(&ped) {
        cap.mode = CaptiveMode::Dead;
        return g.notify("Captive is dead.");
    }

    match cap.mode {
        CaptiveMode::HeldAtSafehouse { .. } => {
            // Pick captive back up from safehouse into transit!
            if let Some(b) = cap.safehouse_blip.take() {
                let _ = g.remove_blip(b);
            }
            let _ = ped.clear_tasks();
            let _ = ped.follow(&me.entity(), Vec3::new(0.0, -1.6, 0.0), Gait::Run, Some(60_000));
            cap.mode = CaptiveMode::InTransit {
                assigned_vehicle: None,
                assigned_seat: None,
                last_task_ms: now,
            };
            let msg = format!(
                "Picked up {}! Ransom value locked at ${}.",
                cap.profile.archetype.label(),
                cap.current_ransom
            );
            let _ = g.subtitle(&msg, 4000);
        }
        CaptiveMode::InTransit { .. } => {
            // Park/secure captive here!
            let anchor = me.ahead(1.5).unwrap_or_else(|_| me.position().unwrap_or_default());
            if let Ok(Some(veh)) = ped.vehicle() {
                let _ = ped.leave_vehicle_warp(&veh);
            }
            let _ = ped.clear_tasks();
            let _ = ped.teleport(anchor);
            let _ = ped.stand_still(None);

            let sh_blip = g.add_blip(BlipType::LOCATION, anchor).ok();
            if let Some(b) = sh_blip {
                let _ = g.set_blip_style(b, BlipType::PINK, true);
                let _ = g.set_blip_name(b, "Safehouse Hold");
            }
            cap.safehouse_blip = sh_blip;
            cap.profile.base_ransom = cap.current_ransom; // keep any previously grown base
            cap.mode = CaptiveMode::HeldAtSafehouse {
                anchor,
                held_since_ms: now,
                last_warn_heat: 0,
                last_stars_triggered: 0,
            };
            let max_r = (cap.profile.base_ransom as u64 * 5 / 2) as u32;
            let msg = format!(
                "Holding {} here! Ransom grows +${}/min (up to ${}), but police heat will rise.",
                cap.profile.archetype.label(),
                cap.profile.archetype.safehouse_growth_per_min(),
                max_r
            );
            let _ = g.subtitle(&msg, 5000);
        }
        CaptiveMode::Dead => {}
    }
    Ok(())
}

/// Start a ransom handoff drop location (uses map waypoint if >= 60m away, else 250–500m away).
fn action_demand_ransom(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let me_pos = me.position()?;
    let now = g.now_ms();

    let (archetype, ransom_payout, bonus_kind, bonus_value, captive_dead) = {
        let st = state.borrow();
        if st.handoff.is_some() {
            return g.notify("A ransom handoff is already active! Head to the yellow drop blip.");
        }
        let Some(cap) = &st.captive else {
            return g.notify("Kidnap an NPC first before demanding ransom!");
        };
        (
            cap.profile.archetype,
            cap.current_ransom,
            cap.profile.bonus_kind,
            cap.profile.bonus_value,
            matches!(cap.mode, CaptiveMode::Dead),
        )
    };

    // Determine drop location: map waypoint (>= 60m) or deterministic 250-500m point.
    let drop_pos = if let Some((wx, wy)) = g.waypoint() {
        let wz = resolve_ground_z(g, wx, wy, me_pos.z);
        let wp = Vec3::new(wx, wy, wz);
        if me_pos.distance(wp) >= HANDOFF_WAYPOINT_MIN_DIST_M {
            wp
        } else {
            pick_handoff_point(g, me_pos, now)
        }
    } else {
        pick_handoff_point(g, me_pos, now)
    };

    let drop_blip = g.add_blip(BlipType::OBJECTIVE, drop_pos).ok();
    if let Some(b) = drop_blip {
        let _ = g.set_blip_style(b, BlipType::YELLOW, true);
        let _ = g.set_blip_name(b, "Ransom Drop");
    }
    let _ = g.set_waypoint(drop_pos);

    state.borrow_mut().handoff = Some(HandoffMission {
        drop_pos,
        drop_blip,
        phase: HandoffPhase::EnRoute,
        crew: Vec::new(),
        crew_blips: Vec::new(),
        ransom_payout,
        bonus_kind,
        bonus_value,
        archetype,
    });

    let dist = me_pos.distance(drop_pos) as u32;
    let warn = if captive_dead {
        " WARNING: Captive is dead — expect a double-cross ambush!"
    } else {
        " Bring the captive alive for better odds, or go solo and fight for the stash."
    };
    let msg = format!(
        "Ransom call placed! Drop set {}m away (${} + {}).{}",
        dist,
        ransom_payout,
        bonus_kind.label(),
        warn
    );
    let _ = g.subtitle(&msg, 5500);
    viper::log!("kidnap-ransom: {}", msg);
    Ok(())
}

fn pick_handoff_point(g: &Game<'_>, from: Vec3, seed: u64) -> Vec3 {
    let h = mix64(seed ^ 0xA5A5_5A5A_1234_5678);
    let angle = ((h % 360) as f32) * (core::f32::consts::PI / 180.0);
    let dist = HANDOFF_MIN_DIST_M
        + (((h >> 16) % ((HANDOFF_MAX_DIST_M - HANDOFF_MIN_DIST_M) as u64 + 1)) as f32);
    let tx = from.x + approx_cos(angle) * dist;
    let ty = from.y + approx_sin(angle) * dist;
    let tz = resolve_ground_z(g, tx, ty, from.z);
    Vec3::new(tx, ty, tz)
}

/// Accept begging valuables from captive and release them, or cancel/clear active state.
fn action_accept_begging_or_release(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let me = g.player()?;
    let mut st = state.borrow_mut();

    if let Some(mut cap) = st.captive.take() {
        clear_captive_blips(g, &mut cap);
        let was_alive = !matches!(cap.mode, CaptiveMode::Dead)
            && g.ped_from_handle(cap.handle)
                .is_some_and(|p| is_ped_living(&p));

        if let Some(ped) = g.ped_from_handle(cap.handle) {
            if is_ped_living(&ped) {
                if let Ok(Some(veh)) = ped.vehicle() {
                    let _ = ped.leave_vehicle(&veh);
                }
                let _ = ped.clear_tasks();
                let _ = ped.flee_from(&me.entity());
            }
        }

        if let Some(mut ho) = st.handoff.take() {
            cleanup_handoff(g, &mut ho, false);
        }

        if was_alive {
            let payout = cap.profile.beg_offer;
            let _ = me.give_cash(payout);
            st.total_earned = st.total_earned.saturating_add(payout as u64);
            let msg = format!(
                "Accepted begging offer (${} in cash & valuables) and released {}.",
                payout,
                cap.profile.archetype.label()
            );
            let _ = g.subtitle(&msg, 4500);
        } else {
            let _ = g.notify("Cleared dead captive & active handoff.");
        }
        return Ok(());
    }

    if let Some(mut ho) = st.handoff.take() {
        cleanup_handoff(g, &mut ho, true);
        return g.notify("Cancelled active ransom handoff.");
    }

    if st.backseat.is_some() {
        cleanup_backseat(g, &mut st.backseat, true);
        return g.notify("Cancelled backseat ambush.");
    }

    g.notify("No active captive or handoff to release.")
}

// -------------------------------------------------------------------------------------------------
// Periodic Tick Loop (500ms)
// -------------------------------------------------------------------------------------------------

fn on_tick(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<Flow> {
    let Ok(me) = g.player() else {
        return Ok(Flow::Continue);
    };
    let Ok(me_pos) = me.position() else {
        return Ok(Flow::Continue);
    };
    let now = g.now_ms();
    state.borrow_mut().last_player_pos = me_pos;

    tick_captive(g, &me, me_pos, now, state);
    tick_backseat(g, &me, me_pos, now, state);
    tick_handoff(g, &me, me_pos, now, state);

    Ok(Flow::Continue)
}

fn tick_captive(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) {
    let mut st = state.borrow_mut();
    let Some(cap) = st.captive.as_mut() else {
        return;
    };
    if matches!(cap.mode, CaptiveMode::Dead) {
        return;
    }

    let Some(ped) = g.ped_from_handle(cap.handle) else {
        cap.mode = CaptiveMode::Dead;
        clear_captive_blips(g, cap);
        let _ = g.subtitle("Your captive is gone! A ransom handoff will now be a double-cross.", 4000);
        return;
    };
    if !is_ped_living(&ped) {
        cap.mode = CaptiveMode::Dead;
        clear_captive_blips(g, cap);
        let _ = g.subtitle("Your captive died! Showing up to the drop will trigger an ambush.", 4500);
        return;
    }

    match &mut cap.mode {
        CaptiveMode::InTransit {
            assigned_vehicle,
            assigned_seat,
            last_task_ms,
        } => {
            let player_veh = me.vehicle().ok().flatten();
            let cap_veh = ped.vehicle().ok().flatten();

            if let Some(pveh) = player_veh {
                let pveh_h = pveh.handle().ok();
                let in_same_car = cap_veh
                    .as_ref()
                    .and_then(|v| v.handle().ok())
                    .is_some_and(|h| Some(h) == pveh_h);

                if !in_same_car && now.saturating_sub(*last_task_ms) >= 1_500 {
                    *last_task_ms = now;
                    if let Some(seat) = find_free_passenger_seat(&pveh) {
                        *assigned_vehicle = pveh_h;
                        *assigned_seat = Some(seat);
                        let dist = ped
                            .position()
                            .ok()
                            .map(|p| p.distance(me_pos))
                            .unwrap_or(99.0);
                        if dist <= 10.0 {
                            let _ = ped.put_in_vehicle(&pveh, seat);
                        } else {
                            let _ = ped.enter_vehicle(&pveh, seat, Gait::Sprint, Some(8_000));
                        }
                    }
                }
            } else if cap_veh.is_none() && now.saturating_sub(*last_task_ms) >= 3_000 {
                // Player is on foot and captive is on foot — keep them following closely.
                let dist = ped
                    .position()
                    .ok()
                    .map(|p| p.distance(me_pos))
                    .unwrap_or(0.0);
                if dist > 4.5 && dist < 60.0 {
                    *last_task_ms = now;
                    let _ = ped.follow(&me.entity(), Vec3::new(0.0, -1.6, 0.0), Gait::Run, Some(60_000));
                }
            }
        }
        CaptiveMode::HeldAtSafehouse {
            anchor,
            held_since_ms,
            last_warn_heat,
            last_stars_triggered,
        } => {
            // Keep captive standing still at the anchor.
            if let Ok(p) = ped.position() {
                if p.distance(*anchor) > 3.5 {
                    let _ = ped.clear_tasks();
                    let _ = ped.teleport(*anchor);
                    let _ = ped.stand_still(None);
                }
            }

            let elapsed = now.saturating_sub(*held_since_ms);
            let prog = evaluate_safehouse_hold(cap.profile.base_ransom, cap.profile.archetype, elapsed);
            cap.current_ransom = prog.current_ransom;

            if prog.heat_pct >= 50 && *last_warn_heat < 50 {
                *last_warn_heat = 50;
                let _ = g.subtitle(
                    &format!(
                        "Safehouse ransom reached ${} — Police are starting to trace you (50% heat)!",
                        prog.current_ransom
                    ),
                    4500,
                );
            }

            if prog.target_wanted_stars > *last_stars_triggered {
                *last_stars_triggered = prog.target_wanted_stars;
                let cur_wanted = me.wanted_level().unwrap_or(0);
                if cur_wanted < prog.target_wanted_stars {
                    let _ = me.set_wanted_level(prog.target_wanted_stars);
                }
                let _ = g.subtitle(
                    &format!(
                        "Police traced your safehouse! ({}★ Wanted | Ransom: ${})",
                        prog.target_wanted_stars, prog.current_ransom
                    ),
                    5000,
                );
            }
        }
        CaptiveMode::Dead => {}
    }
}

fn tick_backseat(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) {
    let phase = match state.borrow().backseat {
        Some(p) => p,
        None => return,
    };

    match phase {
        BackseatPhase::Hiding {
            vehicle,
            seat,
            started_ms,
            mut lured_driver,
            mut spawned_driver,
        } => {
            let Some(veh) = g.vehicle_from_handle(vehicle) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            // Cancel if player exited the vehicle.
            let player_in_veh = me
                .vehicle()
                .ok()
                .flatten()
                .and_then(|v| v.handle().ok())
                == Some(vehicle);
            if !player_in_veh {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            }

            // Check if a driver has gotten into the driver's seat!
            if let Ok(Some(drv)) = veh.driver() {
                if let Ok(drv_h) = drv.handle() {
                    let dest = resolve_backseat_destination(g, me_pos, me.heading().unwrap_or(0.0));
                    let _ = drv.drive_to(
                        &veh,
                        dest,
                        BACKSEAT_DRIVE_SPEED_MPS,
                        DrivingStyle::NORMAL,
                        BACKSEAT_ARRIVAL_RADIUS_M,
                    );
                    state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                        vehicle,
                        driver: drv_h,
                        spawned_driver,
                        dest,
                        last_drive_cmd_ms: now,
                    });
                    let _ = g.subtitle(
                        "Driver is in! Holding at gunpoint — driving to your waypoint!",
                        4500,
                    );
                    return;
                }
            }

            // After 4s with no driver, lure nearest ambient human ped (or spawn one nearby) to drive.
            if lured_driver.is_none() && now.saturating_sub(started_ms) >= BACKSEAT_LURE_DELAY_MS {
                let me_h = me.handle().ok();
                let sec_h = secondary_player_ped_handle(g);
                let veh_pos = veh.position().unwrap_or(me_pos);
                let mut chosen: Option<Ped<'_>> = None;
                let mut best_d = BACKSEAT_DRIVER_LURE_RANGE_M;

                for ped in g.peds_near(veh_pos, BACKSEAT_DRIVER_LURE_RANGE_M) {
                    let Ok(ph) = ped.handle() else { continue };
                    if Some(ph) == me_h || is_partner_ped(&ped, sec_h) {
                        continue;
                    }
                    if !is_ped_living(&ped) || !is_ped_human(g, &ped) {
                        continue;
                    }
                    if ped.vehicle().ok().flatten().is_some() {
                        continue;
                    }
                    let d = ped.position().map(|p| p.distance(veh_pos)).unwrap_or(999.0);
                    if d < best_d {
                        best_d = d;
                        chosen = Some(ped);
                    }
                }

                if let Some(drv) = chosen {
                    let _ = drv.clear_tasks();
                    let _ = drv.enter_vehicle(&veh, Seat::Driver, Gait::Walk, Some(15_000));
                    lured_driver = drv.handle().ok();
                    let _ = g.subtitle("An NPC is walking up to the car... Stay down!", 3500);
                } else {
                    // Spawn a verified human driver 12m away and have them walk to the car.
                    let model = pick_human_spawn_model(g, veh_pos, 0);
                    let spawn_pos = Vec3::new(
                        veh_pos.x + 10.0,
                        veh_pos.y + 4.0,
                        resolve_ground_z(g, veh_pos.x + 10.0, veh_pos.y + 4.0, veh_pos.z),
                    );
                    if let Ok(drv) = g.spawn_ped(model, spawn_pos, 0.0) {
                        let _ = drv.enter_vehicle(&veh, Seat::Driver, Gait::Walk, Some(15_000));
                        lured_driver = drv.handle().ok();
                        spawned_driver = true;
                        let _ = g.subtitle("The car owner is approaching... Stay hidden!", 3500);
                    }
                }

                state.borrow_mut().backseat = Some(BackseatPhase::Hiding {
                    vehicle,
                    seat,
                    started_ms,
                    lured_driver,
                    spawned_driver,
                });
            }
        }
        BackseatPhase::HoldingDriver {
            vehicle,
            driver,
            spawned_driver,
            dest,
            last_drive_cmd_ms,
        } => {
            let Some(veh) = g.vehicle_from_handle(vehicle) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            let player_in_veh = me
                .vehicle()
                .ok()
                .flatten()
                .and_then(|v| v.handle().ok())
                == Some(vehicle);
            if !player_in_veh {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, false);
                let _ = g.notify("Left vehicle — backseat ambush ended.");
                return;
            }

            let Some(drv) = g.ped_from_handle(driver) else {
                let mut st = state.borrow_mut();
                cleanup_backseat(g, &mut st.backseat, true);
                return;
            };
            if !is_ped_living(&drv) {
                let mut st = state.borrow_mut();
                st.backseat = None;
                let _ = g.notify("Driver died — backseat ambush ended.");
                return;
            }

            if me_pos.distance(dest) <= BACKSEAT_ARRIVAL_RADIUS_M {
                let _ = drv.clear_tasks();
                let mut st = state.borrow_mut();
                st.backseat = None;
                let _ = g.subtitle(
                    "Arrived at waypoint! Exit or press Alt+T to kidnap the driver.",
                    4500,
                );
                return;
            }

            // Re-assert drive task periodically in case traffic startled the driver.
            if now.saturating_sub(last_drive_cmd_ms) >= 5_000 {
                let _ = drv.drive_to(
                    &veh,
                    dest,
                    BACKSEAT_DRIVE_SPEED_MPS,
                    DrivingStyle::NORMAL,
                    BACKSEAT_ARRIVAL_RADIUS_M,
                );
                state.borrow_mut().backseat = Some(BackseatPhase::HoldingDriver {
                    vehicle,
                    driver,
                    spawned_driver,
                    dest,
                    last_drive_cmd_ms: now,
                });
            }
        }
    }
}

fn tick_handoff(
    g: &Game<'_>,
    me: &viper::Player<'_>,
    me_pos: Vec3,
    now: u64,
    state: &Rc<RefCell<ModState>>,
) {
    let mut st = state.borrow_mut();
    let ModState {
        config,
        captive,
        handoff,
        total_ransoms_collected,
        total_earned,
        ..
    } = &mut *st;
    let Some(ho) = handoff.as_mut() else {
        return;
    };

    let mut clear_handoff = false;

    match ho.phase {
        HandoffPhase::EnRoute => {
            if me_pos.distance(ho.drop_pos) <= HANDOFF_SPAWN_RADIUS_M {
                spawn_handoff_crew(g, ho);
                if !ho.crew.is_empty() {
                    ho.phase = HandoffPhase::CrewSpawned;
                    let _ = g.subtitle(
                        "Ransom contact spotted ahead! Approach the yellow marker to make the exchange.",
                        4000,
                    );
                }
            }
        }
        HandoffPhase::CrewSpawned => {
            if me_pos.distance(ho.drop_pos) <= HANDOFF_TRIGGER_RADIUS_M {
                // Determine if captive is alive and present near the drop.
                let (captive_alive, captive_present) = match captive.as_ref() {
                    Some(cap) if !matches!(cap.mode, CaptiveMode::Dead) => {
                        match g.ped_from_handle(cap.handle) {
                            Some(p) if is_ped_living(&p) => {
                                let present = p
                                    .position()
                                    .ok()
                                    .is_some_and(|cp| cp.distance(ho.drop_pos) <= HANDOFF_CAPTIVE_PRESENT_RADIUS_M);
                                (true, present)
                            }
                            _ => (false, false),
                        }
                    }
                    _ => (false, false),
                };

                let roll = (mix64(now ^ 0xDEAD_BEEF_CAFE_BABE) % 100) as u8;
                let outcome = evaluate_handoff_outcome(
                    captive_alive,
                    captive_present,
                    ho.archetype,
                    config.ambush_risk,
                    roll,
                );

                match outcome {
                    HandoffOutcome::PeacefulExchange => {
                        let total = ho.ransom_payout.saturating_add(ho.bonus_value);
                        let _ = me.give_cash(total);
                        *total_ransoms_collected = total_ransoms_collected.saturating_add(1);
                        *total_earned = total_earned.saturating_add(total as u64);

                        // Release captive cleanly!
                        if let Some(mut cap) = captive.take() {
                            clear_captive_blips(g, &mut cap);
                            if let Some(p) = g.ped_from_handle(cap.handle) {
                                if let Ok(Some(veh)) = p.vehicle() {
                                    let _ = p.leave_vehicle(&veh);
                                }
                                let _ = p.clear_tasks();
                                let _ = p.wander();
                            }
                        }
                        if let Some(b) = ho.drop_blip.take() {
                            let _ = g.remove_blip(b);
                        }
                        let _ = g.clear_waypoint();

                        let title = "RANSOM COLLECTED";
                        let sub = format!(
                            "Received ${} + {} (${}) — clean handoff!",
                            ho.ransom_payout,
                            ho.bonus_kind.label(),
                            ho.bonus_value
                        );
                        let _ = g.big_message(title, &sub, 5.0);
                        viper::log!("kidnap-ransom: {}", sub);
                        ho.phase = HandoffPhase::PeacefulComplete { completed_ms: now };
                    }
                    HandoffOutcome::AmbushedWithCaptive
                    | HandoffOutcome::DoubleCrossAmbushNoCaptive
                    | HandoffOutcome::DoubleCrossAmbushCaptiveDead => {
                        // Turn contact & guards hostile and mark them with red blips!
                        for &h in &ho.crew {
                            if let Some(p) = g.ped_from_handle(h) {
                                let _ = p.set_relationship_group(HATES_PLAYER_GROUP);
                                let _ = p.clear_tasks();
                                let _ = p.fight(me);
                                if let Ok(b) = g.add_blip_on_ped(BlipType::LOCATION, &p) {
                                    let _ = g.set_blip_style(b, BlipType::RED, true);
                                    let _ = g.set_blip_name(b, "Ambush Hostile");
                                    ho.crew_blips.push(b);
                                }
                            }
                        }
                        if let Some(b) = ho.drop_blip.take() {
                            let _ = g.remove_blip(b);
                        }
                        let msg = match outcome {
                            HandoffOutcome::DoubleCrossAmbushCaptiveDead => {
                                "They found out the captive is dead! Clear the ambush crew to take the ransom stash!"
                            }
                            HandoffOutcome::DoubleCrossAmbushNoCaptive => {
                                "No hostage! They know it's a double-cross — take them out to loot the ransom!"
                            }
                            _ => match ho.archetype {
                                NpcArchetype::WealthyVip => {
                                    "Trap! The VIP's armed bodyguards are ambushing you — clear them to take the cash & jewelry!"
                                }
                                NpcArchetype::CartelTrafficker => {
                                    "Cartel ambush! Wipe out the crew to seize the ransom & drug bag!"
                                }
                                NpcArchetype::Civilian => {
                                    "Ambush! Take out the contact's crew to claim the ransom!"
                                }
                            },
                        };
                        let _ = g.big_message("AMBUSH!", msg, 5.0);
                        viper::log!("kidnap-ransom: ambush triggered ({:?})", outcome);
                        ho.phase = HandoffPhase::AmbushActive;
                    }
                }
            }
        }
        HandoffPhase::AmbushActive => {
            // Check how many crew members remain alive.
            let mut alive_count = 0usize;
            for &h in &ho.crew {
                if let Some(p) = g.ped_from_handle(h) {
                    if is_ped_living(&p) {
                        alive_count += 1;
                    }
                }
            }
            if alive_count == 0 {
                let total = ho.ransom_payout.saturating_add(ho.bonus_value);
                let _ = me.give_cash(total);
                *total_ransoms_collected = total_ransoms_collected.saturating_add(1);
                *total_earned = total_earned.saturating_add(total as u64);

                let sub = format!(
                    "Seized ${} + {} (${}) from the ambush crew!",
                    ho.ransom_payout,
                    ho.bonus_kind.label(),
                    ho.bonus_value
                );
                let _ = g.big_message("AMBUSH CLEARED", &sub, 5.0);
                viper::log!("kidnap-ransom: {}", sub);

                // Clean up dead/finished captive.
                if let Some(mut cap) = captive.take() {
                    clear_captive_blips(g, &mut cap);
                    if let Some(p) = g.ped_from_handle(cap.handle) {
                        if is_ped_living(&p) {
                            let _ = p.clear_tasks();
                            let _ = p.flee_from(&me.entity());
                        }
                    }
                }
                let _ = g.clear_waypoint();
                clear_handoff = true;
            }
        }
        HandoffPhase::PeacefulComplete { completed_ms } => {
            if now.saturating_sub(completed_ms) >= HANDOFF_PEACEFUL_CLEANUP_MS {
                clear_handoff = true;
            }
        }
    }

    if clear_handoff {
        if let Some(mut done_ho) = handoff.take() {
            cleanup_handoff(g, &mut done_ho, false);
        }
    }
}

fn spawn_handoff_crew(g: &Game<'_>, ho: &mut HandoffMission) {
    let total_members = 1 + ho.archetype.handoff_guard_count();
    let offsets: [(f32, f32); 4] = [(0.0, 0.0), (2.4, -1.2), (-2.4, -1.2), (0.0, -2.6)];

    for i in 0..total_members.min(offsets.len()) {
        let (ox, oy) = offsets[i];
        let x = ho.drop_pos.x + ox;
        let y = ho.drop_pos.y + oy;
        let z = resolve_ground_z(g, x, y, ho.drop_pos.z);
        let model = pick_human_spawn_model(g, ho.drop_pos, i);
        if let Ok(ped) = g.spawn_ped(model, Vec3::new(x, y, z), 0.0) {
            if let Some(w) = pick_guard_weapon(g, ho.archetype, i) {
                let _ = g.give_weapon(&ped, w, GUARD_AMMO);
            }
            let _ = ped.stand_still(None);
            if let Ok(h) = ped.handle() {
                ho.crew.push(h);
            }
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Standardized Mod Menu (`Kidnap & Ransom v0.1.0`)
// -------------------------------------------------------------------------------------------------

struct KidnapMenu {
    state: Rc<RefCell<ModState>>,
    last_refresh_ms: u64,
}

impl KidnapMenu {
    fn new(state: Rc<RefCell<ModState>>) -> Self {
        Self {
            state,
            last_refresh_ms: 0,
        }
    }

    fn build_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let status_label = if let Some(ho) = &st.handoff {
            match ho.phase {
                HandoffPhase::EnRoute | HandoffPhase::CrewSpawned => {
                    let dist = st.last_player_pos.distance(ho.drop_pos) as u32;
                    format!("Status: Handoff En Route ({}m)", dist)
                }
                HandoffPhase::AmbushActive => format!(
                    "Status: Ambush Active (${} + {})",
                    ho.ransom_payout,
                    ho.bonus_kind.label()
                ),
                HandoffPhase::PeacefulComplete { .. } => {
                    String::from("Status: Ransom Collected!")
                }
            }
        } else if let Some(cap) = &st.captive {
            match cap.mode {
                CaptiveMode::InTransit { .. } => format!(
                    "Captive: {} (${})",
                    cap.profile.archetype.label(),
                    cap.current_ransom
                ),
                CaptiveMode::HeldAtSafehouse {
                    last_warn_heat,
                    last_stars_triggered,
                    ..
                } => {
                    let heat_tag = if last_stars_triggered > 0 {
                        format!("{}★ Heat!", last_stars_triggered)
                    } else if last_warn_heat >= 50 {
                        String::from("Tracing...")
                    } else {
                        String::from("Growing")
                    };
                    format!(
                        "Holding: {} (${} | {})",
                        cap.profile.archetype.label(),
                        cap.current_ransom,
                        heat_tag
                    )
                }
                CaptiveMode::Dead => format!(
                    "Captive Dead: {} (Double-Cross Risk)",
                    cap.profile.archetype.label()
                ),
            }
        } else if let Some(bs) = st.backseat {
            match bs {
                BackseatPhase::Hiding { .. } => String::from("Status: Backseat Ambush (Hiding)"),
                BackseatPhase::HoldingDriver { .. } => {
                    String::from("Status: Backseat Ambush (Holding Driver)")
                }
            }
        } else {
            format!(
                "Status: No Captive (Collected: {} | ${})",
                st.total_ransoms_collected, st.total_earned
            )
        };

        let hold_label = match &st.captive {
            Some(cap) if matches!(cap.mode, CaptiveMode::HeldAtSafehouse { .. }) => {
                "Pick Up Captive from Safehouse"
            }
            _ => "Hold Captive at Safehouse",
        };

        vec![
            Row::action(status_label),
            Row::action("Threaten & Kidnap Nearby NPC (Alt+T)"),
            Row::action("Backseat Ambush (Alt+B)"),
            Row::action("Demand Ransom (Start Handoff)"),
            Row::action(hold_label),
            Row::action("Accept Begging / Release Captive"),
            Row::toggle("Crowd Witness Heat", st.config.crowd_witness_heat),
            Row::action("Ambush Risk").detail(st.config.ambush_risk.label()),
        ]
    }
}

impl MenuHandler for KidnapMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        load_config(g, &self.state);
        self.last_refresh_ms = g.now_ms();
        Ok(Page::new(
            PAGE_MAIN,
            format!("Kidnap & Ransom v{MOD_VERSION}"),
            self.build_rows(),
        ))
    }

    fn event(&mut self, g: &Game<'_>, m: &mut Menu, event: Event) -> Result<()> {
        let Event::Selected {
            page: PAGE_MAIN,
            row,
        } = event
        else {
            return Ok(());
        };

        match row {
            ROW_STATUS => {}
            ROW_KIDNAP => {
                action_kidnap_npc(g, &self.state)?;
            }
            ROW_BACKSEAT => {
                action_backseat_ambush(g, &self.state)?;
            }
            ROW_DEMAND_RANSOM => {
                action_demand_ransom(g, &self.state)?;
            }
            ROW_HOLD_SAFEHOUSE => {
                action_hold_at_safehouse(g, &self.state)?;
            }
            ROW_ACCEPT_OR_RELEASE => {
                action_accept_begging_or_release(g, &self.state)?;
            }
            ROW_CROWD_HEAT => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.crowd_witness_heat = !st.config.crowd_witness_heat;
                    st.config
                };
                save_config(g, cfg);
            }
            ROW_AMBUSH_RISK => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.ambush_risk = st.config.ambush_risk.cycle();
                    st.config
                };
                save_config(g, cfg);
            }
            _ => {}
        }

        if let Some(p) = m.page_mut() {
            p.set_rows(self.build_rows());
        }
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, m: &mut Menu) {
        let now = g.now_ms();
        if now.saturating_sub(self.last_refresh_ms) >= MENU_REFRESH_MS {
            self.last_refresh_ms = now;
            if let Some(p) = m.page_mut() {
                p.set_rows(self.build_rows());
            }
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Registration & Lifecycle
// -------------------------------------------------------------------------------------------------

#[cfg(not(test))]
fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(ModState::default()));

    m.mod_menu(KidnapMenu::new(Rc::clone(&state)));

    {
        let st = Rc::clone(&state);
        m.action("kidnap_npc", Chord::new(Key::T).alt(), move |g| {
            action_kidnap_npc(g, &st)
        });
    }

    {
        let st = Rc::clone(&state);
        m.action("backseat_ambush", Chord::new(Key::B).alt(), move |g| {
            action_backseat_ambush(g, &st)
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_start(move |g| {
            ensure_launcher_keybindings_seeded();
            load_config(g, &st);
            let tick_st = Rc::clone(&st);
            let id = g.every(TICK_INTERVAL_MS, move |g| on_tick(g, &tick_st));
            st.borrow_mut().tick_task = Some(id);
            viper::log!("kidnap-ransom v{MOD_VERSION} started");
            Ok(())
        });
    }

    {
        let st = Rc::clone(&state);
        m.on_unload(move |g| {
            if let Some(id) = st.borrow_mut().tick_task.take() {
                g.cancel(id);
            }
            cleanup_all(g, &st, true);
            viper::log!("kidnap-ransom v{MOD_VERSION} unloaded cleanly");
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

    #[test]
    fn npc_archetype_classification_and_ransom_ranges() {
        let mut saw_vip = false;
        let mut saw_cartel = false;
        let mut saw_civ = false;

        for i in 0..200u64 {
            let model = 0x1000_0000_0000_0000u64.wrapping_add(i.wrapping_mul(0x1337_BEEF));
            let prof = classify_npc(model, i % 3 == 0, i % 5 == 0);
            match prof.archetype {
                NpcArchetype::WealthyVip => {
                    saw_vip = true;
                    assert!(
                        (8_000..=25_000).contains(&prof.base_ransom),
                        "VIP ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::JewelryBag);
                    assert!((2_500..=6_000).contains(&prof.bonus_value));
                }
                NpcArchetype::CartelTrafficker => {
                    saw_cartel = true;
                    assert!(
                        (5_000..=16_000).contains(&prof.base_ransom),
                        "Cartel ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::DrugBag);
                    assert!((2_000..=5_000).contains(&prof.bonus_value));
                }
                NpcArchetype::Civilian => {
                    saw_civ = true;
                    assert!(
                        (350..=2_200).contains(&prof.base_ransom),
                        "Civilian ransom out of range: {}",
                        prof.base_ransom
                    );
                    assert_eq!(prof.bonus_kind, BonusLootKind::PersonalValuables);
                    assert!((120..=750).contains(&prof.beg_offer));
                }
            }
        }
        assert!(saw_vip && saw_cartel && saw_civ, "must classify all 3 archetypes");

        // Determinism check: same inputs always produce identical profile.
        let a = classify_npc(0xABCD_EF01_2345_6789, true, false);
        let b = classify_npc(0xABCD_EF01_2345_6789, true, false);
        assert_eq!(a, b);
    }

    #[test]
    fn armed_and_leo_resistance_gating() {
        let cop_model = LEO_SECURITY_MODEL_HASHES[0];
        let civ_model = 0x1111_2222_3333_4444;

        assert_eq!(
            evaluate_target_resistance(false, cop_model, false),
            ResistanceOutcome::FightsBackLeo
        );
        assert_eq!(
            evaluate_target_resistance(true, civ_model, false),
            ResistanceOutcome::FightsBackArmed
        );
        assert_eq!(
            evaluate_target_resistance(false, civ_model, true),
            ResistanceOutcome::FightsBackArmed
        );
        assert_eq!(
            evaluate_target_resistance(false, civ_model, false),
            ResistanceOutcome::Complies
        );
    }

    #[test]
    fn crowd_witness_heat_gating() {
        // Disabled -> never panics or raises wanted level
        let off = evaluate_crowd_witness_heat(10, false, 0);
        assert!(!off.witnesses_panic);
        assert_eq!(off.raise_wanted_to, None);

        // 1-2 witnesses -> panic/flee, no wanted star yet
        let few = evaluate_crowd_witness_heat(2, true, 0);
        assert!(few.witnesses_panic);
        assert_eq!(few.raise_wanted_to, None);

        // >= 3 witnesses with 0 wanted -> panic + 1 star wanted
        let crowd = evaluate_crowd_witness_heat(3, true, 0);
        assert!(crowd.witnesses_panic);
        assert_eq!(crowd.raise_wanted_to, Some(1));

        // Already wanted -> don't downgrade or re-trigger
        let already = evaluate_crowd_witness_heat(6, true, 2);
        assert!(already.witnesses_panic);
        assert_eq!(already.raise_wanted_to, None);
    }

    #[test]
    fn safehouse_ransom_growth_and_heat_escalation() {
        // Wealthy VIP: base $10,000 -> cap $25,000 (2.5x), +$1,500/min, +25% heat/min
        let t0 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 0);
        assert_eq!(t0.current_ransom, 10_000);
        assert_eq!(t0.max_ransom, 25_000);
        assert_eq!(t0.heat_pct, 0);
        assert_eq!(t0.target_wanted_stars, 0);

        // After 4 minutes: +$6,000 ($16,000), heat = 100% -> 1 star
        let t4 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 4 * MS_PER_MINUTE);
        assert_eq!(t4.current_ransom, 16_000);
        assert_eq!(t4.heat_pct, 100);
        assert_eq!(t4.target_wanted_stars, 1);

        // After 6 minutes: +$9,000 ($19,000), heat = 150% -> 2 stars
        let t6 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 6 * MS_PER_MINUTE);
        assert_eq!(t6.current_ransom, 19_000);
        assert_eq!(t6.heat_pct, 150);
        assert_eq!(t6.target_wanted_stars, 2);

        // After 20 minutes: capped at 2.5x ($25,000), heat capped at 250% -> 3 stars
        let t20 = evaluate_safehouse_hold(10_000, NpcArchetype::WealthyVip, 20 * MS_PER_MINUTE);
        assert_eq!(t20.current_ransom, 25_000);
        assert_eq!(t20.target_wanted_stars, 3);

        // Civilian: base $1,000 -> cap $2,500, +$500/min, +15% heat/min
        let civ2 = evaluate_safehouse_hold(1_000, NpcArchetype::Civilian, 2 * MS_PER_MINUTE);
        assert_eq!(civ2.current_ransom, 2_000);
        assert_eq!(civ2.heat_pct, 30);
        assert_eq!(civ2.target_wanted_stars, 0);
    }

    #[test]
    fn handoff_outcome_matrix() {
        // Captive dead -> ALWAYS DoubleCrossAmbushCaptiveDead (even with AmbushRisk::Off & roll 99)
        assert_eq!(
            evaluate_handoff_outcome(false, false, NpcArchetype::Civilian, AmbushRisk::Off, 99),
            HandoffOutcome::DoubleCrossAmbushCaptiveDead
        );
        assert!(evaluate_handoff_outcome(false, true, NpcArchetype::WealthyVip, AmbushRisk::Off, 99).is_ambush());

        // Captive alive but NOT present -> ALWAYS DoubleCrossAmbushNoCaptive
        assert_eq!(
            evaluate_handoff_outcome(true, false, NpcArchetype::Civilian, AmbushRisk::Off, 99),
            HandoffOutcome::DoubleCrossAmbushNoCaptive
        );

        // Captive alive & present with AmbushRisk::Off -> ALWAYS PeacefulExchange
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Off, 0),
            HandoffOutcome::PeacefulExchange
        );

        // Captive alive & present with AmbushRisk::Normal:
        // Cartel chance = 45%: roll 44 -> ambush, roll 45 -> peaceful
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Normal, 44),
            HandoffOutcome::AmbushedWithCaptive
        );
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::CartelTrafficker, AmbushRisk::Normal, 45),
            HandoffOutcome::PeacefulExchange
        );

        // Wealthy VIP on High = 60%: roll 59 -> ambush, roll 60 -> peaceful
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::WealthyVip, AmbushRisk::High, 59),
            HandoffOutcome::AmbushedWithCaptive
        );
        assert_eq!(
            evaluate_handoff_outcome(true, true, NpcArchetype::WealthyVip, AmbushRisk::High, 60),
            HandoffOutcome::PeacefulExchange
        );
    }

    #[test]
    fn toml_keybind_seeding_preserves_user_rebinds() {
        // Fresh empty file seeds both defaults.
        let seeded = seed_missing_keybindings_toml("").expect("should seed empty toml");
        let (cfg, _) = Config::parse(&seeded);
        assert_eq!(cfg.get("keys.kidnap_npc"), Some(DEFAULT_KEY_KIDNAP_NPC));
        assert_eq!(cfg.get("keys.backseat_ambush"), Some(DEFAULT_KEY_BACKSEAT_AMBUSH));

        // Second pass is a no-op.
        assert_eq!(seed_missing_keybindings_toml(&seeded), None);

        // Existing user rebind is never overwritten, while missing key is added.
        let partial = "[keys]\nkidnap_npc = \"Ctrl+K\"\n[mod]\ncustom = \"yes\"\n";
        let updated = seed_missing_keybindings_toml(partial).expect("should add missing backseat_ambush");
        let (cfg2, _) = Config::parse(&updated);
        assert_eq!(cfg2.get("keys.kidnap_npc"), Some("Ctrl+K"));
        assert_eq!(cfg2.get("keys.backseat_ambush"), Some(DEFAULT_KEY_BACKSEAT_AMBUSH));
        assert_eq!(cfg2.get("mod.custom"), Some("yes"));
    }
}
