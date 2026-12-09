//! Enemy Marker (`enemy-marker` v0.2.3): scans and marks nearby hostile enemies,
//! cops/law enforcement, gang members, and guard/K9 attack dogs with color-coded
//! minimap blips and universal 3D-projected Scaleform overhead markers (works on
//! Darner, LARP, AND VIctory — zero `scene3d` requirement, visible through cover
//! and while using Focus), plus hostile relationship-group propagation and an
//! optional anti-ambush close-spawn blocker.
//!
//! Key bindings (all configurable in VIper Launcher -> Key Bindings):
//! - Mod Menu (`menu`): auto-assigned a free `F5`–`F12` key via `m.mod_menu(...)`
//! - `mark_now`: Run a timed pulse scan around the player (default duration: 3 min)
//! - `clear_marks`: Immediately remove all active marks & deactivate scanning
//! - `toggle_auto_mark`: Toggle Auto-Mark Always (persisted & auto-loaded on startup)

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::fmt::Write;

use viper::commands::Args;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::outfit_drawables::{soldier_model_hashes, KNOWN_SOLDIER_MODELS};
use viper::weapons::{HANDS, UNARMED};
use viper::{
    Blip, BlipType, Flow, Game, Key, Mod, Movie, MovieArg, Ped, Result, ScriptHandle, TaskId,
    TaskKind, Vec3,
};
use viper_rt::engine::{self, Pool};
use viper_rt::layout::game as g_layout;
use viper_rt::math;
use viper_rt::ui;

#[cfg(not(test))]
viper::register!(register);

static MARKERS_GFX: &[u8] = include_bytes!("../movie/markers.gfx");

// -------------------------------------------------------------------------------------------------
// Menu Page & Row Constants
// -------------------------------------------------------------------------------------------------

const PAGE_MAIN: u32 = 0;

const ROW_MARK_NOW: usize = 0;
const ROW_CLEAR_MARKS: usize = 1;
const ROW_AUTO_MARK: usize = 2;
const ROW_SCAN_RANGE: usize = 3;
const ROW_DURATION: usize = 4;
const ROW_MARK_HOSTILES: usize = 5;
const ROW_MARK_COPS: usize = 6;
const ROW_MARK_GANGS: usize = 7;
const ROW_MARK_DOGS: usize = 8;
const ROW_SHOW_BLIPS: usize = 9;
const ROW_SHOW_OVERHEAD: usize = 10;
const ROW_SPAWN_BLOCK_MODE: usize = 11;
const ROW_SPAWN_BLOCK_RADIUS: usize = 12;
const ROW_BLOCKED_COUNT: usize = 13;

// -------------------------------------------------------------------------------------------------
// Configuration Presets & Timing Constants
// -------------------------------------------------------------------------------------------------

/// Configurable scan range presets (metres).
const RANGE_PRESETS: [f32; 5] = [25.0, 50.0, 75.0, 100.0, 150.0];
const DEFAULT_RANGE_IDX: usize = 1; // 50 m

/// Configurable timed-scan duration presets (`None` = Until Cleared).
const DURATION_PRESETS: [Option<u64>; 4] = [
    Some(60_000),  // 1 min
    Some(180_000), // 3 min (default)
    Some(300_000), // 5 min
    None,          // Until Cleared
];
const DURATION_LABELS: [&str; 4] = ["1 min", "3 min", "5 min", "Until Cleared"];
const DEFAULT_DURATION_IDX: usize = 1; // 3 min

/// Configurable anti-ambush close-spawn blocker radius presets (metres).
const BLOCK_RADIUS_PRESETS: [f32; 6] = [15.0, 25.0, 30.0, 35.0, 50.0, 75.0];
const DEFAULT_BLOCK_RADIUS_IDX: usize = 2; // 30 m

/// Maximum tracked targets (sorted closest-first; matches 48-slot Scaleform overlay pool).
const MAX_TRACKED: usize = 48;
/// Cap active minimap blips so we never exhaust GTA VI's blip pool.
const MAX_BLIPS: usize = 48;

/// Repeating tick interval (ms) for smooth 60Hz camera-projected overhead markers.
const TICK_INTERVAL_MS: u64 = 16;
/// Periodic scan interval (ms) while Auto-Mark, timed pulse, or close-spawn blocker is active.
const RESCAN_INTERVAL_MS: u64 = 200;
/// Menu live-refresh interval (ms) while the menu is open.
const MENU_REFRESH_MS: u64 = 350;
/// Window (ms) after a ped's last gunshot during which they count as actively hostile.
const RECENT_SHOT_WINDOW_MS: u32 = 45_000;
/// Distance (m) within which a guard-breed dog next to marked threats is flagged as a guard/K9 dog.
const GUARD_DOG_THREAT_RADIUS: f32 = 28.0;

/// Grace window (ms) after init, enabling spawn blocker, or teleporting > 50m.
const SPAWN_GRACE_MS: u64 = 3_000;
/// Player movement jump (m) between scans that triggers a fresh grace window (teleport/zone load).
const TELEPORT_RESET_DIST: f32 = 50.0;
/// Window (ms) after a brand-new ped materializes inside block radius during which delayed script
/// weapon/aggro assignment still counts as an ambush spawn.
const FRESH_CLOSE_SPAWN_WINDOW_MS: u64 = 1_200;
/// Wide seeding radius (m) so pre-existing peds you walk toward are already in `known_peds`.
const SPAWN_SEED_RADIUS: f32 = 200.0;
/// Soft upper bound on tracked ped handles in `SpawnTracker`.
const MAX_KNOWN_PEDS: usize = 2_048;
/// Distance (m) within which a live ped in `known_peds` is NEVER evicted.
const KNOWN_PED_PROTECT_RADIUS: f32 = 150.0;
/// Distance (m) beyond which a ped in `known_peds` is pruned as far away.
const KNOWN_PED_PRUNE_RADIUS: f32 = 250.0;
/// Minimum interval (ms) between anti-ambush HUD notifications.
const BLOCK_NOTIFY_COOLDOWN_MS: u64 = 1_500;
/// Max unique hostile relationship-group exemplars tested per scan.
const MAX_GROUP_EXEMPLARS: usize = 8;

// -------------------------------------------------------------------------------------------------
// Verified GTA VI 1.0.2.1 Script Natives & AI Task IDs
// -------------------------------------------------------------------------------------------------

/// `(Handle ped1, Handle ped2) -> u32` (`game_scarlett_master.exe` RVA `0x04BCE450`):
/// how `ped1`'s relationship group treats `ped2`'s relationship group
/// (`0 = Companion`, `1 = Respect`, `2 = Like`, `3 = Neutral`, `4 = Dislike`, `5 = Hate`).
const NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;
/// `(Handle ped) -> bool` (`game_scarlett_master.exe` RVA `0x04BD0A10`):
/// true when the ped archetype's species is `0` or `joaat("species_human")` (`0xF6A70676`).
const NATIVE_IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
/// `(Handle ped, i32 taskType) -> bool` (`game_scarlett_master.exe` RVA `0x044BEC30`):
/// true when `taskType` is currently active in the ped's `CQueriableInterface`.
const NATIVE_GET_IS_TASK_ACTIVE: u64 = 0x3855_BEAA_4F89_FCCE;

/// Verified GTA VI 1.0.2.1 AI combat task type IDs (see `viper_layout::game`):
/// `CTaskThreatResponse` (autonomous AI combat AND scripted `TASK_COMBAT_PED`).
const TASK_TYPE_THREAT_RESPONSE: i32 = 402;
/// `CTaskCombatClosestTargetInArea` (`TASK_COMBAT_AREA`).
const TASK_TYPE_COMBAT_AREA: i32 = 341;

/// Relationship levels (`0 = Companion`, `1 = Respect`, `2 = Like`, `3 = Neutral`, `4 = Dislike`, `5 = Hate`).
const REL_COMPANION: u32 = 0;
const REL_RESPECT: u32 = 1;
const REL_LIKE: u32 = 2;
const REL_DISLIKE: u32 = 4;
const REL_HATE: u32 = 5;

/// Persistent `g.store()` keys.
const KEY_AUTO_MARK: &str = "enemy_marker.auto_mark";
const KEY_RANGE_IDX: &str = "enemy_marker.range_idx";
const KEY_DURATION_IDX: &str = "enemy_marker.duration_idx";
const KEY_MARK_HOSTILES: &str = "enemy_marker.mark_hostiles";
const KEY_MARK_COPS: &str = "enemy_marker.mark_cops";
const KEY_MARK_GANGS: &str = "enemy_marker.mark_gangs";
const KEY_MARK_DOGS: &str = "enemy_marker.mark_dogs";
const KEY_SHOW_BLIPS: &str = "enemy_marker.show_blips";
const KEY_SHOW_OVERHEAD: &str = "enemy_marker.show_markers_3d";
const KEY_SPAWN_BLOCK_MODE: &str = "enemy_marker.spawn_block_mode";
const KEY_SPAWN_BLOCK_RADIUS_IDX: &str = "enemy_marker.spawn_block_radius_idx";

// -------------------------------------------------------------------------------------------------
// Verified GTA VI 1.0.2.1 Ped Model Hashes (LEO, Gang, Dog/K9)
// -------------------------------------------------------------------------------------------------

/// Verified GTA VI law enforcement, SWAT, ranger, corrections, coast guard, navy & security models.
const LEO_MODEL_HASHES: &[u64] = &[
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
    0x1790_F600_F07B_321B, // s_f_m_dirtycops_00
    0xDFD6_736E_AE43_BE37, // cs_dirtycop_01
    0x1BEA_588A_CACF_75AD, // cs_dirtycop_02
    0xCE2C_08B1_3D84_309F, // cs_parole_officer
    0xE309_3586_4A8F_DB5A, // s_m_x_aa_armoredswat_00
    0x7836_2824_84C6_4B0B, // s_m_x_aa_coastguardtacticallight_00
    0xEE73_56B2_4682_FB94, // s_m_x_aa_elitecoastguard_00
    0xD69B_1466_8E2B_5676, // s_m_x_aa_coastguardboat_00
    0x7C16_0984_8CA4_9D85, // s_m_x_aa_coastguard_00
    0x12CD_96FF_8452_592A, // s_f_x_aa_coastguard_00
    0x3FDC_A8BF_D9F8_00AE, // s_m_x_aa_navycombat_00
    0x4A7B_7AF9_8F05_BE42, // s_m_x_aa_navycasual_00
    0x6CDD_53B4_F85A_54FC, // s_m_x_aa_navypilot_00
    0xA562_4D7F_943B_F2D0, // s_m_x_aa_parkranger_00
    0x9B6F_2398_3ACB_EF8A, // s_f_x_aa_parkranger_00
    0x578E_3969_C3F1_BC3A, // s_m_x_aa_securityguardprison_00
    0x212D_3BAB_9825_1FFB, // s_f_x_aa_securityguardprison_00
    0x397A_DC12_AC14_EEE3, // s_f_m_prison_guard_00
    0x0F02_0235_CF8C_75C3, // s_m_x_aa_securityguard_00
    0x15F5_FCD0_2A72_293B, // s_f_x_aa_securityguard_00
    0x7A05_60E1_931C_1ECE, // s_m_x_aa_securityguardbank_00
    0x19C1_DCF5_03E4_D576, // s_f_x_aa_securityguardbank_00
    0x5104_8E72_E85E_B5C5, // s_m_x_aa_securityguardwarehouse_00
    0xF2F7_05FE_98F8_F648, // s_f_x_aa_securityguardwarehouse_00
    0x4F7F_22ED_2A21_D0A6, // s_m_x_aa_securityguardzoo_00
    0x338C_29CB_996D_7D58, // s_m_x_aa_privatesecurityhighend_00
    0x1DB6_8386_91F1_88B1, // s_f_x_aa_privatesecurityhighend_00
    0x416B_E529_F932_4D33, // s_m_x_aa_privatesecurityhigh_00
    0x24FD_B1D4_81F8_D0EE, // s_m_x_aa_sprunksecurity_00
    0x6D71_37FE_5BA4_2A8B, // s_m_x_aa_lplsecurity_00
    0x3282_AC60_5A54_387E, // s_m_x_cellerica_security
    0xF7A6_C86F_38CF_FD2D, // s_m_x_cellerica_security_01
];

/// Verified GTA VI gang & criminal human ped models (men & women).
const GANG_MODEL_HASHES: &[u64] = &[
    0xB71C_A950_F8EA_DFE5, // g_m_m_polillanegra_00
    0x99AA_B817_C549_B47E, // g_m_m_polillanegra_01
    0xA761_2A34_7C55_134D, // g_m_m_polillanegra_02
    0x9739_BBF7_7830_0C33, // g_f_m_polillanegra_00
    0x724A_BB11_BF7F_968F, // g_m_m_cashcity_00
    0xBD77_0653_8568_67A6, // g_f_m_cashcity_00
    0xC678_1EFA_67D2_DAE7, // g_m_m_kingfishers_00
    0xE042_58F0_C237_7648, // g_f_m_kingfishers_00
    0xF409_F72C_EE49_EDE6, // g_m_m_finalchapter_00
    0x1FBF_3726_A9B8_6031, // g_f_m_finalchapter_00
    0xBC9F_F63E_CE77_DB3C, // g_m_m_koltandassoc_00
    0x3140_9CE6_2C25_0BDE, // g_f_m_koltandassoc_00
    0xDB2B_16EA_614D_F668, // g_m_m_fap_00
    0x206A_F37D_527C_B3E0, // g_m_m_fap_01
    0x344F_A2B9_A6AE_A164, // g_m_m_fap_02
    0x2565_FF1B_35C1_66F7, // g_f_m_fap_02
    0x3A97_8560_BD62_CDE3, // g_m_m_guardia_00
    0xD507_B1E6_ED90_A635, // g_f_m_guardia_00
    0x0CF7_D6E4_2B58_5A9F, // g_m_m_penthouse_security_00
    0xAFC1_AF61_FA61_5800, // g_m_m_penthouse_security_01
    0x24EB_DE8C_8D81_E063, // g_m_m_cmp_chop_00
    0x604B_DCAD_2724_22B4, // g_m_m_cmp_grlab_00
    0x68DB_25F7_5050_B20C, // g_m_m_cmp_wpnex_00
    0x8B26_CEBE_69D2_2564, // g_m_m_cmp_indwg_00
    0xE530_E201_D561_E896, // g_m_m_cmp_ccart_00
    0xF469_F100_A0C9_9134, // a_m_x_aa_criminalcity_casual_mixed_mid_00
    0x3BB7_CAE8_B803_23BC, // a_f_x_aa_criminalcity_mixed_mixed_mid_00
    0xCFEB_96B3_0B15_0631, // a_m_x_aa_criminalrural_casual_mixed_mid_00
    0xC92F_3BF3_E336_6B87, // a_f_x_aa_criminalrural_mixed_mixed_mid_00
];

/// Verified GTA VI guard / K9 / attack dog breeds (German Shepherd, Belgian Malinois, Rottweiler,
/// Doberman, Pit Bull Terrier, Boxer, Catahoula Cur, Carolina, Foxhound).
const GUARD_DOG_MODEL_HASHES: &[u64] = &[
    0x1CFE_14F5_5D98_CE23, // crm_dog_shepherdgerman_m_00
    0xCBA2_2053_E601_503A, // crm_dog_shepherdgerman_f_00
    0xA404_2CEB_CB47_589E, // crm_dog_shepherdgermanstray_m_00
    0x9358_E3A8_4ADD_3C63, // crm_dog_malinoisbelgian_m_00
    0xF392_8FEB_8B3A_9E6A, // crm_dog_malinoisbelgian_f_00
    0x3CD1_5BC7_AE86_F886, // crm_dog_rottweiler_m_00
    0x3B73_1846_4FD7_8059, // crm_dog_rottweiler_f_00
    0xD067_B5F0_EDEA_FCCF, // crm_dog_rottweilerstray_m_00
    0x72FA_12A8_666E_FEF6, // crm_dog_pinscherdoberman_m_00
    0x0D21_8D6D_1BC9_A48E, // crm_dog_pinscherdoberman_f_00
    0x93E7_B257_92C9_42F7, // crm_dog_terrierbullpitamerican_m_00
    0x21C2_2A21_438D_2714, // crm_dog_terrierbullpitamerican_f_00
    0xE502_DFE9_7EC6_494E, // crm_dog_terrierbullpitamericanstray_m_00
    0xDD85_8E36_C437_48F1, // crm_dog_boxer_m_00
    0x696A_D784_7185_03C1, // crm_dog_boxer_f_00
    0x9957_5132_1914_7E9C, // crm_dog_boxerstray_m_00
    0x757D_29DD_008C_9A10, // crm_dog_catahoulacur_m_00
    0x69B3_CE59_5C36_A94F, // crm_dog_catahoulacur_f_00
    0xA907_2816_5725_A86D, // crm_dog_catahoulacurstray_m_00
    0xED44_18E4_994E_2A59, // crm_dog_carolina_m_00
    0x567E_5686_EE64_E605, // crm_dog_carolinastray_m_00
    0xF32D_8887_26E0_B25E, // crm_dog_carolinastray_f_00
    0xF214_BEDD_CCA5_D317, // crm_dog_foxhoundamerican_m_00
    0x5301_19CE_2C8C_2C7B, // crm_dog_foxhoundamerican_f_00
];

/// Additional verified GTA VI dog breeds (for combat/mission/charging dog detection).
const OTHER_DOG_MODEL_HASHES: &[u64] = &[
    0x7B17_DF6E_9F69_4C8F, // crm_dog_shepherdaustralian_m_00
    0xDBBA_7C3D_07B7_6953, // crm_dog_collieborder_m_00
    0x4FE7_CCDE_F490_A242, // crm_dog_collieborder_f_00
    0x3F6A_C9CC_0528_4F83, // crm_dog_collieborderstray_m_00
    0x9067_2F82_474E_460F, // crm_dog_retrieverlabrador_m_00
    0xC9B1_F359_8F91_1CB1, // crm_dog_retrieverlabradorstray_m_00
    0xAC85_42F2_AC43_8A96, // crm_dog_retrieverlabradorstray_f_00
    0x86F5_82C8_46A9_860E, // crm_dog_poodlestandard_m_00
    0xA09E_6949_41B7_6EC4, // crm_dog_poodlestandard_f_00
    0xC968_E544_7A26_CB76, // crm_dog_bulldogfrench_m_00
    0x524F_727E_17D9_E3DA, // crm_dog_bulldogfrench_f_00
    0xBF09_68D0_E726_B44C, // crm_dog_bulldogfrenchstray_m_00
    0x4CEF_56F7_4A60_D46A, // crm_dog_chihuahua_m_00
    0x1FC1_05F7_12AC_5FFE, // crm_dog_chihuahua_f_00
    0xD0D9_D90B_4952_D157, // crm_dog_chihuahuastray_m_00
    0xEB46_F305_5CFC_D3B6, // crm_dog_maltese_m_00
    0x28AA_5A0B_4023_564A, // crm_dog_maltese_f_00
    0xA4BC_4033_28D2_5299, // crm_dog_terrieryorkshire_m_00
    0x8948_195E_4814_E12E, // crm_dog_terrieryorkshire_f_00
];

fn is_guard_dog_model(hash: u64) -> bool {
    GUARD_DOG_MODEL_HASHES.contains(&hash)
}

fn is_any_dog_model(hash: u64) -> bool {
    GUARD_DOG_MODEL_HASHES.contains(&hash) || OTHER_DOG_MODEL_HASHES.contains(&hash)
}

fn is_unarmed_or_hidden_weapon(hash: u32) -> bool {
    hash == 0
        || hash == UNARMED.hash()
        || hash == HANDS.hash()
        || g_layout::HIDDEN_WEAPONS.contains(&hash)
}

// -------------------------------------------------------------------------------------------------
// Target Classification & Data Structures
// -------------------------------------------------------------------------------------------------

/// Unique identity for a live ped in the entity pool: `(entity_address, pool_slot_and_gen)`.
type EntityKey = (usize, u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetKind {
    Hostile,
    Cop,
    Gang,
    Dog,
}

impl TargetKind {
    /// Index into `movie/Main.hx` `MarkerSlot.variants` (0=Red, 1=Blue, 2=Amber, 3=Pink).
    fn overlay_variant(self) -> u8 {
        match self {
            Self::Hostile => 0,
            Self::Cop => 1,
            Self::Gang => 2,
            Self::Dog => 3,
        }
    }

    fn head_z_offset(self, in_vehicle: bool) -> f32 {
        match self {
            Self::Dog => 0.75,
            _ if in_vehicle => 1.05,
            _ => 1.15,
        }
    }

    fn blip_base_type(self) -> BlipType {
        match self {
            Self::Hostile | Self::Dog => BlipType::ENEMY,
            Self::Cop | Self::Gang => BlipType::OBJECTIVE,
        }
    }

    fn blip_colour_style(self) -> BlipType {
        match self {
            Self::Hostile => BlipType::RED,
            Self::Cop => BlipType::BLUE,
            Self::Gang => BlipType::YELLOW,
            Self::Dog => BlipType::PINK,
        }
    }

    fn blip_label(self) -> &'static str {
        match self {
            Self::Hostile => "Enemy",
            Self::Cop => "Cop / LEO",
            Self::Gang => "Gang Member",
            Self::Dog => "Attack Dog / K9",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpawnBlockMode {
    Off = 0,
    Despawn = 1,
    AutoNeutralize = 2,
}

impl SpawnBlockMode {
    fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::Despawn,
            2 => Self::AutoNeutralize,
            _ => Self::Off,
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Off => Self::Despawn,
            Self::Despawn => Self::AutoNeutralize,
            Self::AutoNeutralize => Self::Off,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Despawn => "Despawn (Remove)",
            Self::AutoNeutralize => "Auto-Neutralize",
        }
    }

    fn is_enabled(self) -> bool {
        self != Self::Off
    }
}

/// Entry for a brand-new ped that materialized inside `block_radius`.
#[derive(Clone, Copy, Debug)]
struct RecentCloseSpawn {
    first_seen_ms: u64,
    /// Health observed on first sight (raised if a mission script boosts it before any damage).
    /// Any drop below this value means the ped took damage (e.g. shot by the player) and must
    /// immediately be exempted from close-spawn blocking forever.
    initial_health: f32,
}

/// Safe anti-ambush close-spawn detector.
///
/// Tracks every ped handle seen in a wide radius so pre-existing peds you walk toward are NEVER
/// mistaken for ambush spawns. Only brand-new ped handles that materialize within
/// `block_radius` AFTER the 3-second grace window (init / toggle-on / player teleport > 50m),
/// and have NOT taken damage since first sight, are flagged as fresh close spawns.
struct SpawnTracker {
    initialized: bool,
    grace_until_ms: u64,
    last_player_pos: Option<Vec3>,
    /// Live ped handles we have already seen -> last observed distance from player (m).
    known_peds: BTreeMap<EntityKey, f32>,
    /// Brand-new peds that materialized inside `block_radius`.
    /// Kept for `FRESH_CLOSE_SPAWN_WINDOW_MS` to catch mission scripts that assign weapons or
    /// hostile relationship 1-2 ticks after creating the ped.
    recent_close_spawns: BTreeMap<EntityKey, RecentCloseSpawn>,
    /// Peds we already despawned/neutralized so we never double-act or double-count.
    acted_peds: BTreeSet<EntityKey>,
    blocked_count: u64,
    last_notify_ms: u64,
}

impl SpawnTracker {
    fn new() -> Self {
        Self {
            initialized: false,
            grace_until_ms: 0,
            last_player_pos: None,
            known_peds: BTreeMap::new(),
            recent_close_spawns: BTreeMap::new(),
            acted_peds: BTreeSet::new(),
            blocked_count: 0,
            last_notify_ms: 0,
        }
    }

    /// Triggers a fresh grace window (e.g. when the user enables Block Close Spawns).
    fn begin_grace(&mut self, now_ms: u64, player_pos: Option<Vec3>) {
        self.initialized = true;
        self.grace_until_ms = now_ms.saturating_add(SPAWN_GRACE_MS);
        self.last_player_pos = player_pos;
        self.recent_close_spawns.clear();
    }

    /// Updates player position & teleport detection, returning `true` if currently in the grace
    /// window (during which all observed peds are seeded into `known_peds` without blocking).
    fn begin_scan(&mut self, now_ms: u64, player_pos: Vec3) -> bool {
        if !self.initialized {
            self.begin_grace(now_ms, Some(player_pos));
            return true;
        }
        if let Some(prev) = self.last_player_pos {
            if prev.distance(player_pos) > TELEPORT_RESET_DIST {
                self.grace_until_ms = now_ms.saturating_add(SPAWN_GRACE_MS);
                self.recent_close_spawns.clear();
            }
        }
        self.last_player_pos = Some(player_pos);
        // Expire old recent close-spawn entries.
        self.recent_close_spawns.retain(|_, entry| {
            now_ms.saturating_sub(entry.first_seen_ms) <= FRESH_CLOSE_SPAWN_WINDOW_MS
        });
        now_ms < self.grace_until_ms
    }

    /// Evicts a single far-away ped from `known_peds` when at capacity, preferring peds beyond
    /// `KNOWN_PED_PRUNE_RADIUS` (250m) and NEVER evicting any live ped within
    /// `KNOWN_PED_PROTECT_RADIUS` (150m).
    fn evict_one_distant_ped(&mut self) {
        let mut victim: Option<(EntityKey, f32)> = None;
        for (&k, &dist) in &self.known_peds {
            if dist <= KNOWN_PED_PROTECT_RADIUS {
                continue;
            }
            if victim.is_none_or(|(_, best_d)| dist > best_d) {
                victim = Some((k, dist));
            }
        }
        if let Some((k, _)) = victim {
            self.known_peds.remove(&k);
            self.recent_close_spawns.remove(&k);
        }
    }

    /// Observes a living ped at `distance` metres from the player with current health `cur_health`
    /// during the current scan.
    ///
    /// Returns `true` if this ped is an eligible fresh close spawn (materialized within
    /// `block_radius` after the grace window, undamaged since first sight, and not yet acted on).
    fn observe_ped(
        &mut self,
        key: EntityKey,
        distance: f32,
        cur_health: f32,
        block_radius: f32,
        now_ms: u64,
        in_grace: bool,
    ) -> bool {
        let is_new = !self.known_peds.contains_key(&key);
        if is_new {
            if self.known_peds.len() >= MAX_KNOWN_PEDS {
                self.evict_one_distant_ped();
            }
            self.known_peds.insert(key, distance);
            if !in_grace && distance <= block_radius {
                self.recent_close_spawns.insert(
                    key,
                    RecentCloseSpawn {
                        first_seen_ms: now_ms,
                        initial_health: cur_health,
                    },
                );
            }
        } else {
            // Refresh last known distance so nearby live peds stay protected from eviction.
            self.known_peds.insert(key, distance);
        }

        if in_grace || self.acted_peds.contains(&key) {
            return false;
        }

        if let Some(entry) = self.recent_close_spawns.get_mut(&key) {
            // If the ped took ANY damage since first sight (e.g. shot by the player), immediately
            // exempt it and lock it in `known_peds` so it can NEVER be despawned.
            if cur_health < entry.initial_health {
                self.recent_close_spawns.remove(&key);
                return false;
            }
            if cur_health > entry.initial_health {
                entry.initial_health = cur_health;
            }
            distance <= block_radius
        } else {
            false
        }
    }

    /// Records that we acted on (despawned/neutralized) `key`.
    fn mark_acted(&mut self, key: EntityKey) {
        self.recent_close_spawns.remove(&key);
        self.acted_peds.insert(key);
        self.blocked_count = self.blocked_count.saturating_add(1);
    }

    /// Prunes dead, despawned, or out-of-range (> 250m) ped keys so sets stay strictly bounded.
    fn retain_live<F>(&mut self, mut is_live_in_range: F)
    where
        F: FnMut(&EntityKey) -> bool,
    {
        self.known_peds.retain(|k, _| is_live_in_range(k));
        self.recent_close_spawns.retain(|k, _| is_live_in_range(k));
        self.acted_peds.retain(|k| is_live_in_range(k));
    }
}

#[derive(Clone, Copy)]
struct MarkedTarget {
    kind: TargetKind,
    pos: Vec3,
    distance: f32,
    in_vehicle: bool,
}

#[derive(Clone, Copy)]
struct TrackedBlip {
    blip: Blip,
    kind: TargetKind,
}

#[derive(Clone, Copy, Default)]
struct ScanStats {
    hostile: usize,
    cop: usize,
    gang: usize,
    dog: usize,
    hostile_rel: usize,
    ai_combat: usize,
    mission_hostile: usize,
    group_propagated: usize,
    blocked_spawns: usize,
    scanned_peds: usize,
}

/// Returns `true` for player companions & friendly allies (`0 = Companion`, `1 = Respect`, `2 = Like`).
#[inline]
fn is_player_ally(rel: Option<u32>) -> bool {
    matches!(rel, Some(REL_COMPANION | REL_RESPECT | REL_LIKE))
}

/// Returns `true` for active hostility (`4 = Dislike`, `5 = Hate`), ignoring `255` (`None`).
#[inline]
fn is_hostile_rel(rel: Option<u32>) -> bool {
    matches!(rel, Some(REL_DISLIKE..=REL_HATE))
}

/// Pure, unit-testable hostile relationship-group exemplar deduplicator.
///
/// Filters out any candidate exemplar that treats a known benign ambient pedestrian as `Companion`
/// (`0`), and collapses exemplars that are mutual `Companion`s (`0` both ways) into one exemplar
/// per hostile relationship group (capped at `MAX_GROUP_EXEMPLARS`).
fn select_hostile_group_exemplars<H, F>(
    raw_exemplars: &[(H, TargetKind)],
    benign_civs: &[H],
    mut rel_between: F,
) -> Vec<(H, TargetKind)>
where
    H: Copy,
    F: FnMut(H, H) -> Option<u32>,
{
    let mut selected: Vec<(H, TargetKind)> = Vec::new();
    for &(ex_h, ex_kind) in raw_exemplars {
        if selected.len() >= MAX_GROUP_EXEMPLARS {
            break;
        }
        // Reject any exemplar that shares a civilian/ambient group with a benign pedestrian.
        let shares_civ_group = benign_civs.iter().any(|&civ_h| {
            rel_between(ex_h, civ_h) == Some(REL_COMPANION)
                && rel_between(civ_h, ex_h) == Some(REL_COMPANION)
        });
        if shares_civ_group {
            continue;
        }
        // Deduplicate: skip if already mutual-Companion with an exemplar we kept.
        let already_covered = selected.iter().any(|&(kept_h, _)| {
            rel_between(ex_h, kept_h) == Some(REL_COMPANION)
                && rel_between(kept_h, ex_h) == Some(REL_COMPANION)
        });
        if !already_covered {
            selected.push((ex_h, ex_kind));
        }
    }
    selected
}

/// Pure, unit-testable hostile relationship-group propagation check.
///
/// If an unclassified non-ally ped is mutual `Companion` (`0` both ways) with any verified
/// non-civilian hostile group exemplar, returns that exemplar's `TargetKind`.
fn match_hostile_group_exemplar<H, F>(
    candidate: H,
    rel_to_player: Option<u32>,
    exemplars: &[(H, TargetKind)],
    mut rel_between: F,
) -> Option<TargetKind>
where
    H: Copy,
    F: FnMut(H, H) -> Option<u32>,
{
    if is_player_ally(rel_to_player) {
        return None;
    }
    for &(ex_h, ex_kind) in exemplars {
        if rel_between(candidate, ex_h) == Some(REL_COMPANION)
            && rel_between(ex_h, candidate) == Some(REL_COMPANION)
        {
            return Some(ex_kind);
        }
    }
    None
}

fn ped_relationship_between(
    g: &Game<'_>,
    ped_a: ScriptHandle,
    ped_b: ScriptHandle,
) -> Option<u32> {
    if ped_a.is_none() || ped_b.is_none() {
        return None;
    }
    let mut a = Args::new();
    a.handle(ped_a).handle(ped_b);
    // SAFETY: verified GTA VI 1.0.2.1 `GET_RELATIONSHIP_BETWEEN_PEDS(Handle, Handle) -> u32`.
    unsafe { g.call_by_hash(NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS, &a, 1) }.map(|r| r.u32())
}

fn ped_relationship_to_player(
    g: &Game<'_>,
    ped_handle: ScriptHandle,
    player_handle: ScriptHandle,
) -> Option<u32> {
    ped_relationship_between(g, ped_handle, player_handle)
}

fn is_ped_human_native(g: &Game<'_>, ped: &Ped<'_>, ped_handle: ScriptHandle) -> bool {
    if !ped_handle.is_none() {
        let mut a = Args::new();
        a.handle(ped_handle);
        // SAFETY: verified GTA VI 1.0.2.1 `IS_PED_HUMAN(Handle) -> bool`.
        if let Some(r) = unsafe { g.call_by_hash(NATIVE_IS_PED_HUMAN, &a, 1) } {
            return r.bool();
        }
    }
    // Fallback if native table lookup is unavailable.
    unsafe { engine::weapons_enabled(ped.address()) }.is_some()
}

fn is_ped_in_ai_combat(g: &Game<'_>, ped_handle: ScriptHandle) -> bool {
    if ped_handle.is_none() {
        return false;
    }
    for task_type in [TASK_TYPE_THREAT_RESPONSE, TASK_TYPE_COMBAT_AREA] {
        let mut a = Args::new();
        a.handle(ped_handle).i32(task_type);
        // SAFETY: verified GTA VI 1.0.2.1 `GET_IS_TASK_ACTIVE(Handle, i32) -> bool`.
        if unsafe { g.call_by_hash(NATIVE_GET_IS_TASK_ACTIVE, &a, 1) }.is_some_and(|r| r.bool()) {
            return true;
        }
    }
    false
}

/// Safely executes the selected anti-ambush action on a newly-spawned close hostile ped.
/// Never calls `SET_ENTITY_AS_MISSION_ENTITY` (known null-write crash on GTA VI 1.0.2.1).
fn execute_spawn_block(ped: &Ped<'_>, pos: Vec3, mode: SpawnBlockMode) -> bool {
    match mode {
        SpawnBlockMode::Off => false,
        SpawnBlockMode::Despawn => {
            let _ = ped.clear_tasks();
            if ped.entity().delete().is_ok() {
                return true;
            }
            // Mission-owned ped refused by `delete()`: disarm, relocate far underground out of
            // the room, and neutralize cleanly so mission kill-counters never softlock.
            let _ = ped.remove_all_weapons();
            let _ = ped.set_position(Vec3::new(pos.x, pos.y, pos.z - 200.0));
            if ped.kill().is_err() {
                let _ = ped.set_health(0);
            }
            true
        }
        SpawnBlockMode::AutoNeutralize => {
            let _ = ped.clear_tasks();
            if ped.kill().is_err() {
                let _ = ped.set_health(0);
            }
            true
        }
    }
}

struct State {
    // Persisted user settings
    auto_mark: bool,
    range_idx: usize,
    duration_idx: usize,
    mark_hostiles: bool,
    mark_cops: bool,
    mark_gangs: bool,
    mark_dogs: bool,
    show_blips: bool,
    show_overhead: bool,
    spawn_block_mode: SpawnBlockMode,
    block_radius_idx: usize,

    // Runtime scan & timer state
    pulse_active: bool,
    pulse_expires_at_ms: Option<u64>,
    last_scan_ms: u64,
    last_menu_refresh_ms: u64,
    tick_task: Option<TaskId>,

    // Anti-ambush close-spawn tracker
    spawn_tracker: SpawnTracker,

    // Active marks (closest-first order in `tracked_order`, up to MAX_TRACKED = 48)
    tracked: BTreeMap<EntityKey, MarkedTarget>,
    tracked_order: Vec<EntityKey>,
    blips: BTreeMap<EntityKey, TrackedBlip>,

    // Cached hashes & sticky confirmed target sets (prevent cover/reload flicker)
    caches_initialized: bool,
    leo_vehicle_hashes: BTreeSet<u64>,
    leo_ped_hashes: BTreeSet<u64>,
    gang_ped_hashes: BTreeSet<u64>,
    weapon_item_hashes: BTreeSet<u32>,
    non_weapon_item_hashes: BTreeSet<u32>,
    confirmed_cops: BTreeSet<EntityKey>,
    confirmed_hostiles: BTreeSet<EntityKey>,
    confirmed_dogs: BTreeSet<EntityKey>,

    // Universal Scaleform overhead marker overlay
    overlay_movie: Option<Movie>,
    overlay_load_failed: bool,
    overlay_visible: bool,
    frame_buf: String,
}

impl State {
    fn new() -> Self {
        Self {
            auto_mark: false,
            range_idx: DEFAULT_RANGE_IDX,
            duration_idx: DEFAULT_DURATION_IDX,
            mark_hostiles: true,
            mark_cops: true,
            mark_gangs: true,
            mark_dogs: true,
            show_blips: true,
            show_overhead: true,
            spawn_block_mode: SpawnBlockMode::Off,
            block_radius_idx: DEFAULT_BLOCK_RADIUS_IDX,
            pulse_active: false,
            pulse_expires_at_ms: None,
            last_scan_ms: 0,
            last_menu_refresh_ms: 0,
            tick_task: None,
            spawn_tracker: SpawnTracker::new(),
            tracked: BTreeMap::new(),
            tracked_order: Vec::new(),
            blips: BTreeMap::new(),
            caches_initialized: false,
            leo_vehicle_hashes: BTreeSet::new(),
            leo_ped_hashes: BTreeSet::new(),
            gang_ped_hashes: BTreeSet::new(),
            weapon_item_hashes: BTreeSet::new(),
            non_weapon_item_hashes: BTreeSet::new(),
            confirmed_cops: BTreeSet::new(),
            confirmed_hostiles: BTreeSet::new(),
            confirmed_dogs: BTreeSet::new(),
            overlay_movie: None,
            overlay_load_failed: false,
            overlay_visible: false,
            frame_buf: String::with_capacity(1024),
        }
    }

    fn scan_range(&self) -> f32 {
        RANGE_PRESETS[self.range_idx.min(RANGE_PRESETS.len() - 1)]
    }

    fn block_radius(&self) -> f32 {
        BLOCK_RADIUS_PRESETS[self.block_radius_idx.min(BLOCK_RADIUS_PRESETS.len() - 1)]
    }

    fn duration_ms(&self) -> Option<u64> {
        DURATION_PRESETS[self.duration_idx.min(DURATION_PRESETS.len() - 1)]
    }

    fn duration_label(&self) -> &'static str {
        DURATION_LABELS[self.duration_idx.min(DURATION_LABELS.len() - 1)]
    }

    fn category_enabled(&self, kind: TargetKind) -> bool {
        match kind {
            TargetKind::Hostile => self.mark_hostiles,
            TargetKind::Cop => self.mark_cops,
            TargetKind::Gang => self.mark_gangs,
            TargetKind::Dog => self.mark_dogs,
        }
    }

    /// Which target categories are eligible for anti-ambush close-spawn blocking:
    /// Hostiles, Gangs, and Attack/Guard Dogs always; Cops only if `Mark Cops / LEO` is enabled.
    fn should_block_kind(&self, kind: TargetKind) -> bool {
        match kind {
            TargetKind::Hostile | TargetKind::Gang | TargetKind::Dog => true,
            TargetKind::Cop => self.mark_cops,
        }
    }

    fn is_marking_active(&self) -> bool {
        self.auto_mark || self.pulse_active
    }

    fn load_settings(&mut self, g: &Game<'_>) {
        let store = g.store();
        if let Some(v) = store.get_bool(KEY_AUTO_MARK) {
            self.auto_mark = v;
        }
        if let Some(v) = store.get_i64(KEY_RANGE_IDX) {
            if v >= 0 && (v as usize) < RANGE_PRESETS.len() {
                self.range_idx = v as usize;
            }
        }
        if let Some(v) = store.get_i64(KEY_DURATION_IDX) {
            if v >= 0 && (v as usize) < DURATION_PRESETS.len() {
                self.duration_idx = v as usize;
            }
        }
        if let Some(v) = store.get_bool(KEY_MARK_HOSTILES) {
            self.mark_hostiles = v;
        }
        if let Some(v) = store.get_bool(KEY_MARK_COPS) {
            self.mark_cops = v;
        }
        if let Some(v) = store.get_bool(KEY_MARK_GANGS) {
            self.mark_gangs = v;
        }
        if let Some(v) = store.get_bool(KEY_MARK_DOGS) {
            self.mark_dogs = v;
        }
        if let Some(v) = store.get_bool(KEY_SHOW_BLIPS) {
            self.show_blips = v;
        }
        if let Some(v) = store.get_bool(KEY_SHOW_OVERHEAD) {
            self.show_overhead = v;
        }
        if let Some(v) = store.get_i64(KEY_SPAWN_BLOCK_MODE) {
            self.spawn_block_mode = SpawnBlockMode::from_i64(v);
        }
        if let Some(v) = store.get_i64(KEY_SPAWN_BLOCK_RADIUS_IDX) {
            if v >= 0 && (v as usize) < BLOCK_RADIUS_PRESETS.len() {
                self.block_radius_idx = v as usize;
            }
        }
    }

    fn save_settings(&self, g: &Game<'_>) {
        let store = g.store();
        let _ = store.set(KEY_AUTO_MARK, self.auto_mark);
        let _ = store.set(KEY_RANGE_IDX, self.range_idx);
        let _ = store.set(KEY_DURATION_IDX, self.duration_idx);
        let _ = store.set(KEY_MARK_HOSTILES, self.mark_hostiles);
        let _ = store.set(KEY_MARK_COPS, self.mark_cops);
        let _ = store.set(KEY_MARK_GANGS, self.mark_gangs);
        let _ = store.set(KEY_MARK_DOGS, self.mark_dogs);
        let _ = store.set(KEY_SHOW_BLIPS, self.show_blips);
        let _ = store.set(KEY_SHOW_OVERHEAD, self.show_overhead);
        let _ = store.set(KEY_SPAWN_BLOCK_MODE, self.spawn_block_mode as i64);
        let _ = store.set(KEY_SPAWN_BLOCK_RADIUS_IDX, self.block_radius_idx);
    }

    fn ensure_caches(&mut self, g: &Game<'_>) {
        if self.caches_initialized {
            return;
        }
        self.caches_initialized = true;

        for &h in LEO_MODEL_HASHES {
            self.leo_ped_hashes.insert(h);
        }
        for &h in &KNOWN_SOLDIER_MODELS {
            self.leo_ped_hashes.insert(h);
        }
        for h in soldier_model_hashes() {
            self.leo_ped_hashes.insert(h);
        }

        for &h in GANG_MODEL_HASHES {
            self.gang_ped_hashes.insert(h);
        }

        for w in engine::weapon_items() {
            if !is_unarmed_or_hidden_weapon(w.hash) {
                self.weapon_item_hashes.insert(w.hash);
            }
        }

        for vm in g.vehicle_models() {
            let label = vm.label();
            if is_leo_vehicle_label(&label) {
                self.leo_vehicle_hashes.insert(vm.model.hash());
            }
        }
    }

    /// Returns true if `hash` is a real weapon item (cached against `engine::item_def`).
    fn is_weapon_item_hash(&mut self, hash: u32) -> bool {
        if is_unarmed_or_hidden_weapon(hash) {
            return false;
        }
        if self.weapon_item_hashes.contains(&hash) {
            return true;
        }
        if self.non_weapon_item_hashes.contains(&hash) {
            return false;
        }
        let is_weapon = engine::item_def(hash)
            .is_some_and(|(ty, _)| ty == g_layout::ITEM_TYPE_WEAPON);
        if is_weapon {
            self.weapon_item_hashes.insert(hash);
        } else {
            self.non_weapon_item_hashes.insert(hash);
        }
        is_weapon
    }

    /// Returns true if the ped holds OR carries any firearm/weapon in its inventory
    /// (catches enemies who are reloading, in cover, climbing, or standing guard holstered).
    fn ped_has_any_weapon(&mut self, ped: &Ped<'_>) -> bool {
        if ped.is_armed().unwrap_or(false) {
            return true;
        }
        let addr = ped.address();
        // SAFETY: `ped` is a live ped from the entity pool inside the game hook.
        let held = unsafe { engine::held_weapon(addr) };
        if !is_unarmed_or_hidden_weapon(held) {
            return true;
        }
        // SAFETY: `ped` is live; `inventory` returns 0 if none and `item_hashes` validates pointers.
        let inv = unsafe { engine::inventory(addr) };
        if inv != 0 {
            let hashes = unsafe { engine::item_hashes(inv) };
            for h in hashes {
                if self.is_weapon_item_hash(h) {
                    return true;
                }
            }
        }
        false
    }

    fn clear_all_blips(&mut self, g: &Game<'_>) {
        let old: Vec<TrackedBlip> = self.blips.values().copied().collect();
        self.blips.clear();
        for tb in old {
            let _ = g.remove_blip(tb.blip);
        }
    }

    fn hide_overhead_overlay(&mut self, g: &Game<'_>) {
        if self.overlay_visible {
            if let Some(mv) = self.overlay_movie.as_mut() {
                let _ = mv.call(g, "root.clear", &[]);
                let _ = mv.call(g, "root.setVisible", &[MovieArg::Bool(false)]);
                mv.hide(g);
            }
            self.overlay_visible = false;
        }
    }

    fn clear_all_marks(&mut self, g: &Game<'_>) {
        self.tracked.clear();
        self.tracked_order.clear();
        self.clear_all_blips(g);
        self.hide_overhead_overlay(g);
        self.pulse_active = false;
        self.pulse_expires_at_ms = None;
    }

    /// Classifies a live human ped into `(TargetKind, is_group_seed)`, or `None` if benign.
    /// `is_group_seed` is true when the ped is a strong hostile/gang exemplar suitable for
    /// hostile relationship-group propagation (excluding cops and non-mission random brawlers).
    #[allow(clippy::too_many_arguments)]
    fn classify_human_ped(
        &mut self,
        g: &Game<'_>,
        ped: &Ped<'_>,
        ped_handle: ScriptHandle,
        key: EntityKey,
        model_hash: u64,
        rel_to_player: Option<u32>,
        is_mission: bool,
        game_time_ms: u32,
        stats: &mut ScanStats,
    ) -> Option<(TargetKind, bool)> {
        // 1. Law Enforcement / Cops / Security / Military
        let in_leo_vehicle = ped
            .vehicle()
            .ok()
            .flatten()
            .and_then(|v| v.model().ok())
            .is_some_and(|m| self.leo_vehicle_hashes.contains(&m.hash()));
        if in_leo_vehicle {
            self.confirmed_cops.insert(key);
        }
        if in_leo_vehicle
            || self.leo_ped_hashes.contains(&model_hash)
            || self.confirmed_cops.contains(&key)
        {
            return Some((TargetKind::Cop, false));
        }

        // 2. Gang Members & Criminals
        if self.gang_ped_hashes.contains(&model_hash) {
            return Some((TargetKind::Gang, true));
        }

        // 3. Sticky confirmed hostiles (prevent flicker while reloading/in cover)
        if self.confirmed_hostiles.contains(&key) {
            let seed = is_hostile_rel(rel_to_player) || is_mission;
            return Some((TargetKind::Hostile, seed));
        }

        // 4. Relationship-group hostility (`4 = Dislike`, `5 = Hate` towards player):
        // Catches mission enemies (camping spots, ambushes), building-spawned gang reinforcements,
        // and territorial guards the moment they spawn — regardless of ped model or drawn weapon!
        if is_hostile_rel(rel_to_player) {
            stats.hostile_rel += 1;
            if is_mission {
                stats.mission_hostile += 1;
            }
            return Some((TargetKind::Hostile, true));
        }

        // 5. Active combat (autonomous AI combat tasks, scripted fight/shoot tasks, or recent gunfire)
        let in_ai_combat = is_ped_in_ai_combat(g, ped_handle);
        let in_fight = ped
            .task_of(TaskKind::FIGHT)
            .is_ok_and(|t| t.status(g).is_active());
        let is_shooting = ped
            .task_of(TaskKind::SHOOT)
            .is_ok_and(|t| t.status(g).is_active());
        let fired_recently = ped.last_fired_ms().is_ok_and(|ts| {
            ts != 0 && game_time_ms.saturating_sub(ts) <= RECENT_SHOT_WINDOW_MS
        });

        if in_ai_combat || in_fight || is_shooting || fired_recently {
            if in_ai_combat {
                stats.ai_combat += 1;
            }
            if is_mission {
                stats.mission_hostile += 1;
            }
            self.confirmed_hostiles.insert(key);
            return Some((TargetKind::Hostile, is_mission));
        }

        // 6. Any non-ally human carrying a firearm/weapon (drawn OR holstered in inventory)
        if !is_player_ally(rel_to_player) && self.ped_has_any_weapon(ped) {
            if is_mission {
                stats.mission_hostile += 1;
            }
            return Some((TargetKind::Hostile, is_mission));
        }

        None
    }

    /// Scans nearby peds within `self.scan_range()` (and seeds a 200m bubble when Close-Spawn
    /// Blocking is enabled), propagates hostile relationship groups & vehicles, blocks fresh
    /// close-range ambush spawns if enabled, sorts marked targets closest-first, keeps up to
    /// `MAX_TRACKED` (48) closest threats, and syncs minimap blips.
    fn scan_in_range(&mut self, g: &Game<'_>) -> ScanStats {
        self.ensure_caches(g);
        let marking_active = self.is_marking_active();
        let block_mode = self.spawn_block_mode;

        if marking_active {
            self.tracked.clear();
            self.tracked_order.clear();
        }

        let mut stats = ScanStats::default();
        if !marking_active && !block_mode.is_enabled() {
            return stats;
        }
        let Ok(me) = g.player() else {
            return stats;
        };
        let Ok(my_pos) = me.position() else {
            return stats;
        };
        let me_addr = me.entity().address();
        let player_handle = me.handle().unwrap_or(ScriptHandle::NONE);
        let mark_radius = self.scan_range();
        let block_radius = self.block_radius();
        let now_ms = g.now_ms();
        let game_time_ms = viper::commands::game_timer(g);

        let in_grace = if block_mode.is_enabled() {
            self.spawn_tracker.begin_scan(now_ms, my_pos)
        } else {
            false
        };

        let classify_radius = if marking_active && block_mode.is_enabled() {
            mark_radius.max(block_radius)
        } else if marking_active {
            mark_radius
        } else {
            block_radius
        };
        let query_radius = if block_mode.is_enabled() {
            classify_radius.max(SPAWN_SEED_RADIUS)
        } else {
            classify_radius
        };

        let mut candidates: Vec<(EntityKey, MarkedTarget, Ped<'_>)> = Vec::new();
        let mut threat_positions: Vec<Vec3> = Vec::new();
        let mut hostile_vehicles: BTreeSet<usize> = BTreeSet::new();
        let mut raw_hostile_exemplars: Vec<(ScriptHandle, TargetKind)> = Vec::new();
        let mut benign_ambient_handles: Vec<ScriptHandle> = Vec::new();

        struct UnclassifiedHuman<'a> {
            key: EntityKey,
            pos: Vec3,
            distance: f32,
            rel_to_player: Option<u32>,
            ped_handle: ScriptHandle,
            veh_addr: Option<usize>,
            is_fresh_close: bool,
            ped: Ped<'a>,
        }
        let mut unclassified_humans: Vec<UnclassifiedHuman<'_>> = Vec::new();

        struct DeferredAnimal<'a> {
            key: EntityKey,
            model_hash: u64,
            pos: Vec3,
            distance: f32,
            rel_to_player: Option<u32>,
            ped_handle: ScriptHandle,
            is_fresh_close: bool,
            ped: Ped<'a>,
        }
        let mut deferred_animals: Vec<DeferredAnimal<'_>> = Vec::new();

        // Pass 1: seed wide-radius SpawnTracker + classify all human peds inside `classify_radius`.
        for ped in g.peds_near(my_pos, query_radius) {
            if ped.address() == me_addr {
                continue;
            }
            if !is_ped_living(&ped) {
                continue;
            }
            let Ok(pos) = ped.position() else {
                continue;
            };
            let key = (ped.address(), ped.slot());
            let distance = my_pos.distance(pos);

            // Always observe into SpawnTracker across the full 200m seed bubble so pre-existing
            // peds you walk toward are already known before entering `block_radius`.
            let is_fresh_close = if block_mode.is_enabled() {
                let cur_health = ped
                    .entity()
                    .health()
                    .map(|(h, _)| h)
                    .unwrap_or_else(|_| ped.health().unwrap_or(0) as f32);
                self.spawn_tracker.observe_ped(
                    key,
                    distance,
                    cur_health,
                    block_radius,
                    now_ms,
                    in_grace,
                )
            } else {
                false
            };

            if distance > classify_radius {
                continue;
            }

            stats.scanned_peds += 1;
            let model_hash = ped.model().map(|m| m.hash()).unwrap_or(0);
            let ped_handle = ped.handle().unwrap_or(ScriptHandle::NONE);
            let rel_to_player = ped_relationship_to_player(g, ped_handle, player_handle);

            // Use verified `IS_PED_HUMAN` so newly-spawned or unarmed human enemies without a
            // weapon manager yet are NEVER misrouted into the animal pass!
            if is_any_dog_model(model_hash) || !is_ped_human_native(g, &ped, ped_handle) {
                deferred_animals.push(DeferredAnimal {
                    key,
                    model_hash,
                    pos,
                    distance,
                    rel_to_player,
                    ped_handle,
                    is_fresh_close,
                    ped,
                });
                continue;
            }

            let is_ambient = ped.is_ambient().unwrap_or(true);
            let is_mission = !is_ambient;
            let veh_addr = ped.vehicle().ok().flatten().map(|v| v.address());

            let Some((kind, is_group_seed)) = self.classify_human_ped(
                g,
                &ped,
                ped_handle,
                key,
                model_hash,
                rel_to_player,
                is_mission,
                game_time_ms,
                &mut stats,
            ) else {
                if is_ambient
                    && !is_player_ally(rel_to_player)
                    && benign_ambient_handles.len() < 3
                    && !ped_handle.is_none()
                {
                    benign_ambient_handles.push(ped_handle);
                }
                unclassified_humans.push(UnclassifiedHuman {
                    key,
                    pos,
                    distance,
                    rel_to_player,
                    ped_handle,
                    veh_addr,
                    is_fresh_close,
                    ped,
                });
                continue;
            };

            if matches!(kind, TargetKind::Hostile | TargetKind::Gang) {
                if let Some(va) = veh_addr {
                    hostile_vehicles.insert(va);
                }
                if is_group_seed && !ped_handle.is_none() {
                    raw_hostile_exemplars.push((ped_handle, kind));
                }
            }

            // Anti-ambush check for newly materialized close threats.
            if is_fresh_close
                && !is_player_ally(rel_to_player)
                && self.should_block_kind(kind)
                && execute_spawn_block(&ped, pos, block_mode)
            {
                self.spawn_tracker.mark_acted(key);
                stats.blocked_spawns += 1;
                continue;
            }

            threat_positions.push(pos);
            if marking_active && distance <= mark_radius && self.category_enabled(kind) {
                candidates.push((
                    key,
                    MarkedTarget {
                        kind,
                        pos,
                        distance,
                        in_vehicle: veh_addr.is_some(),
                    },
                    ped,
                ));
            }
        }

        // Pass 1b: Hostile Relationship-Group & Vehicle Propagation.
        // Catches unalerted / unarmed gang & mission squadmates sharing the exact same hostile
        // relationship group (mutual Companion `0` with a non-civilian hostile exemplar) or
        // riding in the same reinforcement vehicle as a confirmed hostile/gang ped.
        if !unclassified_humans.is_empty()
            && (!raw_hostile_exemplars.is_empty() || !hostile_vehicles.is_empty())
        {
            let exemplars = select_hostile_group_exemplars(
                &raw_hostile_exemplars,
                &benign_ambient_handles,
                |a, b| ped_relationship_between(g, a, b),
            );
            for u in unclassified_humans {
                if is_player_ally(u.rel_to_player) {
                    continue;
                }
                let propagated_kind = if u.veh_addr.is_some_and(|va| hostile_vehicles.contains(&va))
                {
                    Some(TargetKind::Hostile)
                } else if !u.ped_handle.is_none() && !exemplars.is_empty() {
                    match_hostile_group_exemplar(u.ped_handle, u.rel_to_player, &exemplars, |a, b| {
                        ped_relationship_between(g, a, b)
                    })
                } else {
                    None
                };

                let Some(kind) = propagated_kind else {
                    continue;
                };
                stats.group_propagated += 1;
                if kind == TargetKind::Hostile {
                    self.confirmed_hostiles.insert(u.key);
                }

                if u.is_fresh_close
                    && self.should_block_kind(kind)
                    && execute_spawn_block(&u.ped, u.pos, block_mode)
                {
                    self.spawn_tracker.mark_acted(u.key);
                    stats.blocked_spawns += 1;
                    continue;
                }

                threat_positions.push(u.pos);
                if marking_active && u.distance <= mark_radius && self.category_enabled(kind) {
                    candidates.push((
                        u.key,
                        MarkedTarget {
                            kind,
                            pos: u.pos,
                            distance: u.distance,
                            in_vehicle: u.veh_addr.is_some(),
                        },
                        u.ped,
                    ));
                }
            }
        }

        // Pass 2: classify hostile / guard / police K9 / mission attack dogs.
        if self.mark_dogs || block_mode.is_enabled() {
            for a in deferred_animals {
                let in_ai_combat = is_ped_in_ai_combat(g, a.ped_handle);
                let in_fight = in_ai_combat
                    || a.ped
                        .task_of(TaskKind::FIGHT)
                        .is_ok_and(|t| t.status(g).is_active());
                let hostile_rel = is_hostile_rel(a.rel_to_player);
                let is_known_dog = is_any_dog_model(a.model_hash);
                let is_guard_breed = is_guard_dog_model(a.model_hash);
                let is_mission = !a.ped.is_ambient().unwrap_or(true);
                let near_threat = threat_positions
                    .iter()
                    .any(|&tp| tp.distance(a.pos) <= GUARD_DOG_THREAT_RADIUS);

                // Detect a dog actively charging at the player.
                let charging_player = if is_known_dog && a.distance <= 22.0 && a.distance > 0.5 {
                    a.ped.velocity().ok().is_some_and(|vel| {
                        let spd = vel.length();
                        if spd < 3.2 {
                            return false;
                        }
                        let to_player = my_pos - a.pos;
                        let inv_d = 1.0 / a.distance;
                        let dir = to_player * inv_d;
                        (vel.dot(dir) / spd) > 0.55
                    })
                } else {
                    false
                };

                let is_hostile_dog = self.confirmed_dogs.contains(&a.key)
                    || in_fight
                    || hostile_rel
                    || (is_known_dog
                        && (is_mission || charging_player || (is_guard_breed && near_threat)));

                if is_hostile_dog {
                    if hostile_rel {
                        stats.hostile_rel += 1;
                    }
                    if in_ai_combat {
                        stats.ai_combat += 1;
                    }
                    if in_fight || charging_player {
                        self.confirmed_dogs.insert(a.key);
                    }

                    if a.is_fresh_close
                        && !is_player_ally(a.rel_to_player)
                        && self.should_block_kind(TargetKind::Dog)
                        && execute_spawn_block(&a.ped, a.pos, block_mode)
                    {
                        self.spawn_tracker.mark_acted(a.key);
                        stats.blocked_spawns += 1;
                        continue;
                    }

                    if marking_active && self.mark_dogs && a.distance <= mark_radius {
                        candidates.push((
                            a.key,
                            MarkedTarget {
                                kind: TargetKind::Dog,
                                pos: a.pos,
                                distance: a.distance,
                                in_vehicle: false,
                            },
                            a.ped,
                        ));
                    }
                }
            }
        }

        if stats.blocked_spawns > 0 {
            let total_blocked = self.spawn_tracker.blocked_count;
            viper::log!(
                "enemy-marker v0.2.3: blocked {} close ambush spawn(s) via {} within {:.0}m (total={})",
                stats.blocked_spawns,
                block_mode.label(),
                block_radius,
                total_blocked
            );
            if now_ms.saturating_sub(self.spawn_tracker.last_notify_ms) >= BLOCK_NOTIFY_COOLDOWN_MS
            {
                self.spawn_tracker.last_notify_ms = now_ms;
                let _ = g.notify(&format!(
                    "Ambush blocked: {} spawn(s) ({}) — total: {}",
                    stats.blocked_spawns,
                    block_mode.label(),
                    total_blocked
                ));
            }
        }

        if marking_active {
            // Sort strictly by closest distance so nearby enemies are NEVER evicted by pool/hash order!
            candidates.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance));
            if candidates.len() > MAX_TRACKED {
                candidates.truncate(MAX_TRACKED);
            }

            for (key, target, _) in &candidates {
                match target.kind {
                    TargetKind::Hostile => stats.hostile += 1,
                    TargetKind::Cop => stats.cop += 1,
                    TargetKind::Gang => stats.gang += 1,
                    TargetKind::Dog => stats.dog += 1,
                }
                self.tracked.insert(*key, *target);
                self.tracked_order.push(*key);
            }

            self.sync_blips_with_peds(g, &candidates);
        }

        // Prune dead/despawned entries from sticky confirmed sets & distant/dead entries from SpawnTracker.
        self.prune_confirmed_sets(my_pos);
        stats
    }

    fn prune_confirmed_sets(&mut self, player_pos: Vec3) {
        let still_alive = |&(addr, slot): &EntityKey| -> bool {
            if Pool::Peds.slot_of(addr) != Some(slot) {
                return false;
            }
            // SAFETY: slot verified live in `Pool::Peds`.
            unsafe { engine::death_state(addr) == 0 }
        };
        self.confirmed_cops.retain(still_alive);
        self.confirmed_hostiles.retain(still_alive);
        self.confirmed_dogs.retain(still_alive);
        // Only prune SpawnTracker entries that no longer exist, are dead, or are > 250m away.
        // Live peds within 150m (and up to 250m) are NEVER evicted.
        self.spawn_tracker.retain_live(|&(addr, slot)| {
            if Pool::Peds.slot_of(addr) != Some(slot) {
                return false;
            }
            // SAFETY: slot verified live in `Pool::Peds`.
            if unsafe { engine::death_state(addr) != 0 } {
                return false;
            }
            let pos = unsafe { engine::position(addr) };
            pos.is_finite() && player_pos.distance(pos) <= KNOWN_PED_PRUNE_RADIUS
        });
    }

    /// Fast O(tracked) live position refresh (runs every 16ms for silky-smooth overhead tracking).
    fn refresh_tracked_fast(&mut self, g: &Game<'_>) {
        if self.tracked.is_empty() {
            return;
        }
        let Ok(me) = g.player() else {
            return;
        };
        let Ok(my_pos) = me.position() else {
            return;
        };

        let (mark_hostiles, mark_cops, mark_gangs, mark_dogs) = (
            self.mark_hostiles,
            self.mark_cops,
            self.mark_gangs,
            self.mark_dogs,
        );
        let mut remove_keys: Vec<EntityKey> = Vec::new();
        for (&key, target) in self.tracked.iter_mut() {
            let enabled = match target.kind {
                TargetKind::Hostile => mark_hostiles,
                TargetKind::Cop => mark_cops,
                TargetKind::Gang => mark_gangs,
                TargetKind::Dog => mark_dogs,
            };
            if !enabled {
                remove_keys.push(key);
                continue;
            }
            let (addr, slot) = key;
            if Pool::Peds.slot_of(addr) != Some(slot) {
                remove_keys.push(key);
                continue;
            }
            // SAFETY: `Pool::Peds.slot_of(addr) == Some(slot)` proves `addr` is the same live CPed.
            let dead = unsafe { engine::death_state(addr) != 0 };
            if dead {
                remove_keys.push(key);
                continue;
            }
            let pos = unsafe { engine::position(addr) };
            if !pos.is_finite() {
                remove_keys.push(key);
                continue;
            }
            target.pos = pos;
            target.distance = my_pos.distance(pos);
            target.in_vehicle = unsafe { engine::ped_vehicle(addr) }.is_some();
        }

        if !remove_keys.is_empty() {
            for k in remove_keys {
                self.tracked.remove(&k);
                self.confirmed_cops.remove(&k);
                self.confirmed_hostiles.remove(&k);
                self.confirmed_dogs.remove(&k);
                if let Some(tb) = self.blips.remove(&k) {
                    let _ = g.remove_blip(tb.blip);
                }
            }
            self.tracked_order.retain(|k| self.tracked.contains_key(k));
        }

        // Re-sort tracked_order by live distance so closest markers always take priority.
        let tracked_ref = &self.tracked;
        self.tracked_order.sort_by(|a, b| {
            let da = tracked_ref.get(a).map_or(f32::MAX, |t| t.distance);
            let db = tracked_ref.get(b).map_or(f32::MAX, |t| t.distance);
            da.total_cmp(&db)
        });
    }

    fn sync_blips_with_peds(
        &mut self,
        g: &Game<'_>,
        candidates: &[(EntityKey, MarkedTarget, Ped<'_>)],
    ) {
        if !self.show_blips || !self.is_marking_active() {
            self.clear_all_blips(g);
            return;
        }

        let target_count = candidates.len().min(MAX_BLIPS);
        let desired = &candidates[..target_count];

        // Remove stale blips (dead, despawned, out of range, or category changed).
        let stale_keys: Vec<EntityKey> = self
            .blips
            .iter()
            .filter(|(k, tb)| {
                !g.blip_exists(tb.blip)
                    || !desired
                        .iter()
                        .any(|(dk, dt, _)| dk == *k && dt.kind == tb.kind)
            })
            .map(|(k, _)| *k)
            .collect();
        for k in stale_keys {
            if let Some(tb) = self.blips.remove(&k) {
                let _ = g.remove_blip(tb.blip);
            }
        }

        // Attach color-coded entity-following blips for newly discovered targets.
        for (key, target, ped) in desired {
            if self.blips.contains_key(key) {
                continue;
            }
            self.attach_blip(g, *key, ped, target.kind);
        }
    }

    fn attach_blip(&mut self, g: &Game<'_>, key: EntityKey, ped: &Ped<'_>, kind: TargetKind) {
        // Keep headroom in GTA VI's blip pool.
        if let Some((used, cap)) = g.blip_count() {
            if cap > 8 && used >= cap.saturating_sub(8) {
                return;
            }
        }
        if let Ok(blip) = g.add_blip_on_ped(kind.blip_base_type(), ped) {
            let _ = g.set_blip_style(blip, kind.blip_colour_style(), true);
            let _ = g.set_blip_name(blip, kind.blip_label());
            self.blips.insert(key, TrackedBlip { blip, kind });
        }
    }

    /// Projects tracked targets from 3D world space onto the universal Scaleform overlay
    /// (`movie/markers.gfx`), working cleanly on Darner, LARP, AND VIctory.
    fn render_overhead_markers(&mut self, g: &Game<'_>) {
        if !self.is_marking_active() || !self.show_overhead || self.tracked_order.is_empty() {
            self.hide_overhead_overlay(g);
            return;
        }

        if self.overlay_movie.is_none() {
            if self.overlay_load_failed {
                return;
            }
            match g.load_movie(MARKERS_GFX) {
                Ok(mv) => {
                    self.overlay_movie = Some(mv);
                    self.overlay_visible = false;
                }
                Err(e) => {
                    self.overlay_load_failed = true;
                    viper::log!("enemy-marker: failed to load markers.gfx: {e}");
                    return;
                }
            }
        }

        let Some(mv) = self.overlay_movie.as_mut() else {
            return;
        };
        if !mv.ready(g) {
            return;
        }
        if !self.overlay_visible {
            if mv.show(g).is_err() {
                return;
            }
            let _ = mv.call(g, "root.setVisible", &[MovieArg::Bool(true)]);
            self.overlay_visible = true;
        }

        let view = g.rendered_camera();
        let [right, fwd, up] = math::basis_of(view.rotation);
        let fov_deg = if view.fov.is_finite() && view.fov > 1.0 && view.fov < 170.0 {
            view.fov
        } else {
            50.0
        };

        // Compute tan(fov_v / 2) using viper_rt::math::forward (which returns (-sin, cos, 0)).
        let half_fov_rad = (fov_deg * 0.5).to_radians();
        let f_vec = math::forward(half_fov_rad);
        let tan_half_v = if f_vec.y.abs() > 1e-4 {
            (-f_vec.x / f_vec.y).abs()
        } else {
            0.4663 // tan(25 deg) fallback
        };

        // SAFETY: called inside the game hook.
        let (ui_w, ui_h) = unsafe { ui::ui_size() }.unwrap_or((1920.0, 1080.0));
        let (ui_w, ui_h) = if ui_w.is_finite() && ui_h.is_finite() && ui_w >= 320.0 && ui_h >= 240.0
        {
            (ui_w, ui_h)
        } else {
            (1920.0, 1080.0)
        };
        let aspect = ui_w / ui_h;
        let tan_half_h = tan_half_v * aspect;
        let ui_scale = (ui_h / 1080.0).clamp(0.5, 3.0);

        self.frame_buf.clear();
        let mut count = 0usize;

        for &key in &self.tracked_order {
            if count >= MAX_TRACKED {
                break;
            }
            let Some(&target) = self.tracked.get(&key) else {
                continue;
            };
            let head_pos = Vec3::new(
                target.pos.x,
                target.pos.y,
                target.pos.z + target.kind.head_z_offset(target.in_vehicle),
            );
            let d = head_pos - view.position;
            let depth = d.dot(fwd);
            if depth <= 0.35 {
                continue;
            }
            let ndc_x = d.dot(right) / (depth * tan_half_h);
            let ndc_y = d.dot(up) / (depth * tan_half_v);
            if !ndc_x.is_finite()
                || !ndc_y.is_finite()
                || ndc_x < -1.06
                || ndc_x > 1.06
                || ndc_y < -1.06
                || ndc_y > 1.06
            {
                continue;
            }

            let sx = ((0.5 + 0.5 * ndc_x) * ui_w) as i32;
            let sy = ((0.5 - 0.5 * ndc_y) * ui_h) as i32;
            let dist_scale = (18.0 / (depth + 10.0)).clamp(0.55, 1.25);
            let sc_pct = ((dist_scale * ui_scale) * 100.0) as i32;

            if count > 0 {
                self.frame_buf.push(';');
            }
            let _ = write!(
                self.frame_buf,
                "{},{},{},{}",
                target.kind.overlay_variant(),
                sx,
                sy,
                sc_pct
            );
            count += 1;
        }

        let _ = mv.call(g, "root.setFrame", &[MovieArg::Str(&self.frame_buf)]);
    }

    /// Triggers a timed pulse scan (or immediate rescan if Auto-Mark is ON).
    fn trigger_pulse_scan(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        self.pulse_active = true;
        self.pulse_expires_at_ms = self.duration_ms().map(|d| now.saturating_add(d));
        self.last_scan_ms = now;

        let stats = self.scan_in_range(g);
        let (n_hostile, n_cop, n_gang, n_dog) = (stats.hostile, stats.cop, stats.gang, stats.dog);
        let total = n_hostile + n_cop + n_gang + n_dog;
        self.render_overhead_markers(g);

        let range = self.scan_range();
        viper::log!(
            "enemy-marker v0.2.3: marked {} enemies, {} cops, {} gangs, {} dogs in {:.0}m (scanned={}, hostile_rel={}, ai_combat={}, mission_hostile={}, group_propagated={}, blocked={})",
            n_hostile,
            n_cop,
            n_gang,
            n_dog,
            range,
            stats.scanned_peds,
            stats.hostile_rel,
            stats.ai_combat,
            stats.mission_hostile,
            stats.group_propagated,
            stats.blocked_spawns
        );
        if total == 0 {
            if !self.auto_mark {
                self.pulse_active = false;
                self.pulse_expires_at_ms = None;
            }
            let _ = g.notify(&format!("Enemy Marker: no targets found within {range:.0}m"));
        } else {
            let dur_str = if self.auto_mark {
                "Auto"
            } else {
                self.duration_label()
            };
            let _ = g.notify(&format!(
                "Marked {total} in {range:.0}m ({dur_str}): {n_hostile} Enemy, {n_cop} Cop, {n_gang} Gang, {n_dog} Dog"
            ));
        }
    }

    /// Immediately removes all active marks, stops any timed scan, and disables Auto-Mark if active.
    fn deactivate_all(&mut self, g: &Game<'_>) {
        let prev_count = self.tracked.len();
        let was_auto = self.auto_mark;
        self.auto_mark = false;
        self.clear_all_marks(g);
        if was_auto {
            self.save_settings(g);
            let _ = g.notify("Enemy Marker: all marks cleared & Auto-Mark OFF");
        } else if prev_count > 0 {
            let _ = g.notify(&format!("Enemy Marker: cleared {prev_count} mark(s)"));
        } else {
            let _ = g.notify("Enemy Marker: no active marks");
        }
    }

    fn tick(&mut self, g: &Game<'_>) {
        let now = g.now_ms();

        // Check timed pulse expiration (only when Auto-Mark Always is OFF).
        if !self.auto_mark && self.pulse_active {
            if let Some(exp) = self.pulse_expires_at_ms {
                if now >= exp {
                    self.clear_all_marks(g);
                    let _ = g.notify("Enemy Marker: timed scan expired");
                    return;
                }
            }
        }

        let marking_active = self.is_marking_active();
        if !marking_active {
            if !self.tracked.is_empty() || !self.blips.is_empty() || self.overlay_visible {
                self.clear_all_marks(g);
            }
            if !self.spawn_block_mode.is_enabled() {
                return;
            }
        }

        // Rescan periodically whenever Auto-Mark, Timed Pulse, OR Block Close Spawns is active
        // so newly aggroed, newly spawned, or pop-in ambush enemies are caught immediately.
        if self.last_scan_ms == 0 || now.saturating_sub(self.last_scan_ms) >= RESCAN_INTERVAL_MS {
            let _ = self.scan_in_range(g);
            self.last_scan_ms = now;
        } else if marking_active {
            self.refresh_tracked_fast(g);
        }

        if marking_active {
            self.render_overhead_markers(g);
        }
    }

    fn remaining_timer_text(&self, now_ms: u64) -> Option<String> {
        if self.auto_mark || !self.pulse_active {
            return None;
        }
        match self.pulse_expires_at_ms {
            Some(exp) => {
                let rem_s = exp.saturating_sub(now_ms) / 1000;
                let mins = rem_s / 60;
                let secs = rem_s % 60;
                Some(format!("{mins}:{secs:02}"))
            }
            None => Some(String::from("Active")),
        }
    }

    fn counts_by_kind(&self) -> (usize, usize, usize, usize) {
        let mut h = 0usize;
        let mut c = 0usize;
        let mut g = 0usize;
        let mut d = 0usize;
        for t in self.tracked.values() {
            match t.kind {
                TargetKind::Hostile => h += 1,
                TargetKind::Cop => c += 1,
                TargetKind::Gang => g += 1,
                TargetKind::Dog => d += 1,
            }
        }
        (h, c, g, d)
    }
}

fn is_ped_living(ped: &Ped<'_>) -> bool {
    if !ped.is_alive() {
        return false;
    }
    if ped.death_state().is_ok_and(|d| d.is_dead()) {
        return false;
    }
    if ped.health().is_ok_and(|h| h <= 0) {
        return false;
    }
    true
}

// -------------------------------------------------------------------------------------------------
// Strict Law Enforcement Vehicle Classifier (zero civilian cars)
// -------------------------------------------------------------------------------------------------

fn has_word(haystack: &str, word: &str) -> bool {
    let hb = haystack.as_bytes();
    let wb = word.as_bytes();
    if wb.is_empty() || wb.len() > hb.len() {
        return false;
    }
    let is_alnum = |b: u8| b.is_ascii_alphanumeric();
    let mut i = 0;
    while i + wb.len() <= hb.len() {
        if &hb[i..i + wb.len()] == wb {
            let left_ok = i == 0 || !is_alnum(hb[i - 1]);
            let right_ok = i + wb.len() == hb.len() || !is_alnum(hb[i + wb.len()]);
            if left_ok && right_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

fn is_leo_vehicle_label(label: &str) -> bool {
    let n = label.to_ascii_lowercase();
    if n.trim().is_empty() {
        return false;
    }
    const EXCLUDE: &[&str] = &[
        "hellfire", "spitfire", "firebolt", "firebird", "wildfire", "crossfire",
        "bicycle", "ambulance", "fire truck", "firetruck", "firetruk",
    ];
    if EXCLUDE.iter().any(|s| n.contains(s)) {
        return false;
    }
    const LEO_SUBSTRS: &[&str] = &[
        "police",
        "vcpd",
        "lspd",
        "lcpd",
        "sheriff",
        "park ranger",
        "pranger",
        "deputy",
        "bcso",
        "lssd",
        "vcso",
        "lcso",
        "swat",
        "noose",
        "prison bus",
        "pbus",
        "riot",
        "bearcat",
        "unmarked",
        "interceptor",
        "highway patrol",
        "state trooper",
        "trooper",
        "patrol car",
        "patrol suv",
        "patrol cruiser",
        "police cruiser",
        "armored police",
    ];
    if LEO_SUBSTRS.iter().any(|s| n.contains(s)) {
        return true;
    }
    ["fbi", "fib", "rcv", "swat", "riot", "noose", "cop", "patrol"]
        .iter()
        .any(|w| has_word(&n, w))
}

// -------------------------------------------------------------------------------------------------
// In-Game Mod Menu (`m.mod_menu`)
// -------------------------------------------------------------------------------------------------

struct EnemyMarkerMenu {
    state: Rc<RefCell<State>>,
}

impl EnemyMarkerMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let mut st = self.state.borrow_mut();
        let now = g.now_ms();
        st.last_menu_refresh_ms = now;

        let range = st.scan_range();
        let total = st.tracked.len();
        let (n_hostile, n_cop, n_gang, n_dog) = st.counts_by_kind();

        let mark_detail = if let Some(rem) = st.remaining_timer_text(now) {
            format!("{total} ({rem})")
        } else if st.auto_mark {
            format!("{total} live")
        } else {
            format!("{range:.0}m")
        };

        let clear_detail = if total > 0 {
            format!("{total} active")
        } else {
            String::from("none")
        };

        let rows = alloc::vec![
            Row::action("Mark Enemies Now")
                .detail(mark_detail)
                .description(
                    "Scan & mark all enemies, cops, gangs & attack dogs in range (bindable as 'mark_now')"
                ),
            Row::action("Clear All Marks")
                .detail(clear_detail)
                .description(
                    "Immediately remove all blips & overhead markers and stop scanning (bindable as 'clear_marks')"
                ),
            Row::toggle("Auto-Mark Always (Autoload)", st.auto_mark)
                .description(
                    "Continuously mark all targets in range automatically & auto-load on game start (bindable as 'toggle_auto_mark')"
                ),
            Row::action("Scan Range")
                .detail(format!("{range:.0}m"))
                .description("Cycle scan radius: 25m -> 50m -> 75m -> 100m -> 150m"),
            Row::action("Mark Duration")
                .detail(st.duration_label())
                .description("Duration for 'Mark Enemies Now': 1 min -> 3 min -> 5 min -> Until Cleared"),
            Row::toggle("Mark Hostile Enemies", st.mark_hostiles)
                .detail(format!("{n_hostile}"))
                .description("Mark hostile-relationship, mission, combat & armed enemies — drawn OR holstered (Red)"),
            Row::toggle("Mark Cops / LEO", st.mark_cops)
                .detail(format!("{n_cop}"))
                .description("Mark police, sheriff, SWAT, rangers, security & military units (Blue)"),
            Row::toggle("Mark Gang Members", st.mark_gangs)
                .detail(format!("{n_gang}"))
                .description("Mark gang members & street criminals (Yellow/Amber)"),
            Row::toggle("Mark Attack Dogs / K9", st.mark_dogs)
                .detail(format!("{n_dog}"))
                .description("Mark guard dogs, police K9s, mission dogs & attacking canines (Pink)"),
            Row::toggle("Show Minimap Blips", st.show_blips)
                .description("Attach color-coded live-tracking blips on the minimap and pause map"),
            Row::toggle("Show Overhead Markers", st.show_overhead)
                .description("Draw color-coded 3D-projected overhead chevrons on all runtimes (visible through cover & in Focus)"),
            Row::action("Block Close Spawns")
                .detail(st.spawn_block_mode.label())
                .description(
                    "Anti-ambush: block brand-new hostile reinforcements popping in nearby (Off -> Despawn (Remove) -> Auto-Neutralize)"
                ),
            Row::action("Block Spawn Radius")
                .detail(format!("{:.0}m", st.block_radius()))
                .description("Radius around player to block pop-in ambush spawns: 15m -> 25m -> 30m -> 35m -> 50m -> 75m"),
            Row::action("Blocked Spawns")
                .detail(format!("{}", st.spawn_tracker.blocked_count))
                .description("Total close-range ambush spawns blocked this session (select to reset counter)"),
        ];

        let title = if st.auto_mark {
            format!("Enemy Marker (Auto — {total} in {range:.0}m)")
        } else if let Some(rem) = st.remaining_timer_text(now) {
            format!("Enemy Marker ({total} marked — {rem})")
        } else {
            format!("Enemy Marker ({range:.0}m)")
        };

        Page::new(PAGE_MAIN, title, rows)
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

impl MenuHandler for EnemyMarkerMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let should_refresh = {
            let st = self.state.borrow();
            g.now_ms().saturating_sub(st.last_menu_refresh_ms) >= MENU_REFRESH_MS
        };
        if !should_refresh {
            return;
        }
        if menu.page().is_some_and(|p| p.id == PAGE_MAIN) {
            self.refresh_main(g, menu);
        } else {
            self.state.borrow_mut().last_menu_refresh_ms = g.now_ms();
        }
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_MARK_NOW,
            } => {
                self.state.borrow_mut().trigger_pulse_scan(g);
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_CLEAR_MARKS,
            } => {
                self.state.borrow_mut().deactivate_all(g);
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_AUTO_MARK,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.auto_mark = on;
                    st.save_settings(g);
                    if on {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    } else if !st.pulse_active {
                        st.clear_all_marks(g);
                    }
                }
                let _ = g.notify(if on {
                    "Enemy Marker: Auto-Mark Always ON (autoload saved)"
                } else {
                    "Enemy Marker: Auto-Mark Always OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SCAN_RANGE,
            } => {
                let new_r = {
                    let mut st = self.state.borrow_mut();
                    st.range_idx = (st.range_idx + 1) % RANGE_PRESETS.len();
                    st.save_settings(g);
                    if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    }
                    st.scan_range()
                };
                let _ = g.notify(&format!("Enemy Marker scan range: {new_r:.0}m"));
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_DURATION,
            } => {
                let label = {
                    let mut st = self.state.borrow_mut();
                    st.duration_idx = (st.duration_idx + 1) % DURATION_PRESETS.len();
                    st.save_settings(g);
                    st.duration_label()
                };
                let _ = g.notify(&format!("Enemy Marker duration: {label}"));
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MARK_HOSTILES,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.mark_hostiles = on;
                    st.save_settings(g);
                    if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MARK_COPS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.mark_cops = on;
                    st.save_settings(g);
                    if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MARK_GANGS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.mark_gangs = on;
                    st.save_settings(g);
                    if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MARK_DOGS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.mark_dogs = on;
                    st.save_settings(g);
                    if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                        st.render_overhead_markers(g);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_SHOW_BLIPS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.show_blips = on;
                    st.save_settings(g);
                    if !on {
                        st.clear_all_blips(g);
                    } else if st.is_marking_active() {
                        let now = g.now_ms();
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                    }
                }
                let _ = g.notify(if on {
                    "Enemy Marker minimap blips: ON"
                } else {
                    "Enemy Marker minimap blips: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_SHOW_OVERHEAD,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.show_overhead = on;
                    st.save_settings(g);
                    if on {
                        st.render_overhead_markers(g);
                    } else {
                        st.hide_overhead_overlay(g);
                    }
                }
                let _ = g.notify(if on {
                    "Enemy Marker overhead markers: ON"
                } else {
                    "Enemy Marker overhead markers: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SPAWN_BLOCK_MODE,
            } => {
                let (label, radius) = {
                    let mut st = self.state.borrow_mut();
                    let was_enabled = st.spawn_block_mode.is_enabled();
                    st.spawn_block_mode = st.spawn_block_mode.next();
                    st.save_settings(g);
                    if !was_enabled && st.spawn_block_mode.is_enabled() {
                        let now = g.now_ms();
                        let player_pos = g.player().ok().and_then(|p| p.position().ok());
                        st.spawn_tracker.begin_grace(now, player_pos);
                        st.last_scan_ms = now;
                        let _ = st.scan_in_range(g);
                    }
                    (st.spawn_block_mode.label(), st.block_radius())
                };
                let _ = g.notify(&format!(
                    "Block Close Spawns: {label} ({radius:.0}m)"
                ));
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SPAWN_BLOCK_RADIUS,
            } => {
                let new_r = {
                    let mut st = self.state.borrow_mut();
                    st.block_radius_idx = (st.block_radius_idx + 1) % BLOCK_RADIUS_PRESETS.len();
                    st.save_settings(g);
                    st.block_radius()
                };
                let _ = g.notify(&format!("Block Spawn Radius: {new_r:.0}m"));
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_BLOCKED_COUNT,
            } => {
                let prev = {
                    let mut st = self.state.borrow_mut();
                    let p = st.spawn_tracker.blocked_count;
                    st.spawn_tracker.blocked_count = 0;
                    p
                };
                let _ = g.notify(&format!("Blocked Spawns counter reset (was {prev})"));
                self.refresh_main(g, menu);
            }
            _ => {}
        }
        Ok(())
    }
}

// -------------------------------------------------------------------------------------------------
// Mod Entry Point
// -------------------------------------------------------------------------------------------------

fn register(m: &mut Mod) {
    m.author("VIper").description(
        "Marks nearby hostile enemies, cops/LEO, gang members, and guard/K9 attack dogs with color-coded minimap blips and universal 3D-projected overhead markers, with hostile-group propagation, anti-ambush close-spawn blocker, timed pulse scans, Auto-Mark Always (autoload), and rebindable hotkeys.",
    );

    let state = Rc::new(RefCell::new(State::new()));

    let s_start = Rc::clone(&state);
    m.on_start(move |g| {
        {
            let mut st = s_start.borrow_mut();
            st.load_settings(g);
            st.ensure_caches(g);
            let now = g.now_ms();
            if st.spawn_block_mode.is_enabled() {
                let player_pos = g.player().ok().and_then(|p| p.position().ok());
                st.spawn_tracker.begin_grace(now, player_pos);
                viper::log!(
                    "enemy-marker v0.2.3: Block Close Spawns autoloaded (mode={}, radius={:.0}m)",
                    st.spawn_block_mode.label(),
                    st.block_radius()
                );
            }
            if st.auto_mark || st.spawn_block_mode.is_enabled() {
                st.last_scan_ms = now;
                let _ = st.scan_in_range(g);
                if st.auto_mark {
                    st.render_overhead_markers(g);
                    viper::log!(
                        "enemy-marker v0.2.3: Auto-Mark Always autoloaded (range={:.0}m)",
                        st.scan_range()
                    );
                }
            }
        }

        let s_tick = Rc::clone(&s_start);
        let id = g.every(TICK_INTERVAL_MS, move |g| {
            s_tick.borrow_mut().tick(g);
            Ok(Flow::Continue)
        });
        s_start.borrow_mut().tick_task = Some(id);
        Ok(())
    });

    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        let mut st = s_unload.borrow_mut();
        if let Some(id) = st.tick_task.take() {
            g.cancel(id);
        }
        st.clear_all_marks(g);
        if let Some(mv) = st.overlay_movie.take() {
            mv.release(g);
        }
        Ok(())
    });

    // Rebindable quick actions (unbound by default -> bindable to any F# or key in VIper Key Bindings)
    let s_mark = Rc::clone(&state);
    m.action("mark_now", Key::None, move |g| {
        s_mark.borrow_mut().trigger_pulse_scan(g);
        Ok(())
    });

    let s_clear = Rc::clone(&state);
    m.action("clear_marks", Key::None, move |g| {
        s_clear.borrow_mut().deactivate_all(g);
        Ok(())
    });

    let s_auto = Rc::clone(&state);
    m.action("toggle_auto_mark", Key::None, move |g| {
        let on = {
            let mut st = s_auto.borrow_mut();
            st.auto_mark = !st.auto_mark;
            st.save_settings(g);
            if st.auto_mark {
                let now = g.now_ms();
                st.last_scan_ms = now;
                let _ = st.scan_in_range(g);
                st.render_overhead_markers(g);
            } else if !st.pulse_active {
                st.clear_all_marks(g);
            }
            st.auto_mark
        };
        let _ = g.notify(if on {
            "Enemy Marker: Auto-Mark Always ON"
        } else {
            "Enemy Marker: Auto-Mark Always OFF"
        });
        Ok(())
    });

    // Standardized Mod Menu (auto-assigned a free F5–F12 key by VIper Launcher)
    let s_menu = Rc::clone(&state);
    m.mod_menu(EnemyMarkerMenu { state: s_menu });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_block_mode_roundtrip_and_cycle() {
        assert_eq!(SpawnBlockMode::from_i64(0), SpawnBlockMode::Off);
        assert_eq!(SpawnBlockMode::from_i64(1), SpawnBlockMode::Despawn);
        assert_eq!(SpawnBlockMode::from_i64(2), SpawnBlockMode::AutoNeutralize);
        assert_eq!(SpawnBlockMode::from_i64(99), SpawnBlockMode::Off);

        assert_eq!(SpawnBlockMode::Off.next(), SpawnBlockMode::Despawn);
        assert_eq!(SpawnBlockMode::Despawn.next(), SpawnBlockMode::AutoNeutralize);
        assert_eq!(SpawnBlockMode::AutoNeutralize.next(), SpawnBlockMode::Off);
    }

    #[test]
    fn relationship_helpers_reject_255_none_and_protect_allies() {
        assert!(is_player_ally(Some(0)));
        assert!(is_player_ally(Some(1)));
        assert!(is_player_ally(Some(2)));
        assert!(!is_player_ally(Some(3)));
        assert!(!is_player_ally(Some(4)));
        assert!(!is_player_ally(Some(5)));
        assert!(!is_player_ally(Some(255)));
        assert!(!is_player_ally(None));

        assert!(!is_hostile_rel(Some(0)));
        assert!(!is_hostile_rel(Some(3)));
        assert!(is_hostile_rel(Some(4)));
        assert!(is_hostile_rel(Some(5)));
        assert!(!is_hostile_rel(Some(255)));
        assert!(!is_hostile_rel(None));
    }

    #[test]
    fn spawn_tracker_grace_window_and_walking_into_existing_zone() {
        let mut tracker = SpawnTracker::new();
        let origin = Vec3::new(0.0, 0.0, 0.0);
        let pre_existing: EntityKey = (0x1000, 1);
        let distant_existing: EntityKey = (0x2000, 2);
        let ambush_ped: EntityKey = (0x3000, 3);
        let far_new_ped: EntityKey = (0x4000, 4);

        // Initial scan at t=1000ms starts a 3000ms grace window (until t=4000ms).
        let in_grace = tracker.begin_scan(1_000, origin);
        assert!(in_grace);
        // Peds seen during grace window are seeded, never blocked.
        assert!(!tracker.observe_ped(pre_existing, 10.0, 200.0, 30.0, 1_000, in_grace));
        assert!(!tracker.observe_ped(distant_existing, 65.0, 200.0, 30.0, 1_000, in_grace));

        // Still inside grace window at t=3500ms.
        let in_grace = tracker.begin_scan(3_500, Vec3::new(5.0, 0.0, 0.0));
        assert!(in_grace);

        // After grace window at t=4500ms:
        let in_grace = tracker.begin_scan(4_500, Vec3::new(10.0, 0.0, 0.0));
        assert!(!in_grace);

        // Pre-existing ped at 10m -> NOT blocked.
        assert!(!tracker.observe_ped(pre_existing, 10.0, 200.0, 30.0, 4_500, in_grace));
        // Previously-distant ped that we walked closer to (now 12m) -> NOT blocked!
        assert!(!tracker.observe_ped(distant_existing, 12.0, 200.0, 30.0, 4_500, in_grace));
        // Brand-new ped spawning far away (55m > 30m) -> NOT blocked.
        assert!(!tracker.observe_ped(far_new_ped, 55.0, 200.0, 30.0, 4_500, in_grace));
        // Brand-new ped popping in right beside player (8m <= 30m) -> BLOCKED!
        assert!(tracker.observe_ped(ambush_ped, 8.0, 200.0, 30.0, 4_500, in_grace));

        // Once acted on, it is never double-blocked or double-counted on subsequent ticks.
        tracker.mark_acted(ambush_ped);
        assert_eq!(tracker.blocked_count, 1);
        assert!(!tracker.observe_ped(ambush_ped, 8.0, 200.0, 30.0, 4_700, false));
    }

    #[test]
    fn spawn_tracker_delayed_script_aggro_window() {
        let mut tracker = SpawnTracker::new();
        let origin = Vec3::new(0.0, 0.0, 0.0);
        assert!(tracker.begin_scan(1_000, origin));

        let delayed_ped: EntityKey = (0x5000, 5);
        // Materializes at t=5000ms at 12m (neutral on frame 0, so not acted on yet).
        assert!(!tracker.begin_scan(5_000, origin));
        assert!(tracker.observe_ped(delayed_ped, 12.0, 200.0, 30.0, 5_000, false));

        // 400ms later (t=5400ms), mission script gives it a gun (still undamaged) -> still eligible!
        assert!(!tracker.begin_scan(5_400, origin));
        assert!(tracker.observe_ped(delayed_ped, 12.0, 200.0, 30.0, 5_400, false));

        // After FRESH_CLOSE_SPAWN_WINDOW_MS (1200ms -> t=6300ms), peaceful ped expires -> NOT blocked.
        assert!(!tracker.begin_scan(6_300, origin));
        assert!(!tracker.observe_ped(delayed_ped, 12.0, 200.0, 30.0, 6_300, false));
    }

    #[test]
    fn spawn_tracker_teleport_triggers_grace_window() {
        let mut tracker = SpawnTracker::new();
        assert!(tracker.begin_scan(1_000, Vec3::new(0.0, 0.0, 0.0)));
        assert!(!tracker.begin_scan(5_000, Vec3::new(10.0, 0.0, 0.0)));

        // Teleport 120m away (> 50m threshold) at t=5200ms -> fresh 3s grace window!
        let in_grace = tracker.begin_scan(5_200, Vec3::new(130.0, 0.0, 0.0));
        assert!(in_grace);
        let dest_ped: EntityKey = (0x6000, 6);
        assert!(!tracker.observe_ped(dest_ped, 9.0, 200.0, 30.0, 5_200, in_grace));

        // After teleport grace expires (t=8500ms), dest_ped is known -> NOT blocked.
        let in_grace = tracker.begin_scan(8_500, Vec3::new(130.0, 0.0, 0.0));
        assert!(!in_grace);
        assert!(!tracker.observe_ped(dest_ped, 9.0, 200.0, 30.0, 8_500, in_grace));
    }

    #[test]
    fn spawn_tracker_never_blocks_injured_or_player_shot_ped() {
        let mut tracker = SpawnTracker::new();
        let origin = Vec3::new(0.0, 0.0, 0.0);
        assert!(tracker.begin_scan(1_000, origin));

        let shot_ped: EntityKey = (0x7000, 7);
        // Ambient ped streams in around a corner at t=5000ms with initial health 150.0.
        assert!(!tracker.begin_scan(5_000, origin));
        assert!(tracker.observe_ped(shot_ped, 14.0, 150.0, 30.0, 5_000, false));

        // 200ms later (t=5200ms), player shoots it -> health drops to 120.0 and it turns hostile
        // on the same tick. Must immediately be exempted from recent_close_spawns and NEVER blocked!
        assert!(!tracker.begin_scan(5_200, origin));
        assert!(!tracker.observe_ped(shot_ped, 14.0, 120.0, 30.0, 5_200, false));
        assert!(!tracker.recent_close_spawns.contains_key(&shot_ped));
        assert!(tracker.known_peds.contains_key(&shot_ped));

        // Even if healed back to 150.0 on a later tick, it stays locked in known_peds -> NEVER blocked.
        assert!(!tracker.begin_scan(5_400, origin));
        assert!(!tracker.observe_ped(shot_ped, 14.0, 150.0, 30.0, 5_400, false));

        // Also test script health boost followed by player damage:
        let boosted_ped: EntityKey = (0x7100, 8);
        assert!(tracker.observe_ped(boosted_ped, 10.0, 100.0, 30.0, 5_400, false));
        // Script boosts health to 200.0 on tick 1 -> still eligible (undamaged).
        assert!(!tracker.begin_scan(5_600, origin));
        assert!(tracker.observe_ped(boosted_ped, 10.0, 200.0, 30.0, 5_600, false));
        // Player shoots it (200.0 -> 185.0) on tick 2 -> immediately exempted!
        assert!(!tracker.begin_scan(5_800, origin));
        assert!(!tracker.observe_ped(boosted_ped, 10.0, 185.0, 30.0, 5_800, false));
        assert!(!tracker.recent_close_spawns.contains_key(&boosted_ped));
        assert!(tracker.known_peds.contains_key(&boosted_ped));
    }

    #[test]
    fn spawn_tracker_never_evicts_live_nearby_peds() {
        let mut tracker = SpawnTracker::new();
        let origin = Vec3::new(0.0, 0.0, 0.0);
        assert!(tracker.begin_scan(1_000, origin));
        assert!(!tracker.begin_scan(5_000, origin));

        // Seed a protected nearby ped with the LOWEST EntityKey (which old BTreeSet FIFO/min-key
        // eviction would have evicted first!).
        let nearby_ped: EntityKey = (0x0001, 1);
        assert!(tracker.observe_ped(nearby_ped, 10.0, 200.0, 30.0, 5_000, false));
        // Wait for its fresh window to expire so it's a normal known nearby ped.
        assert!(!tracker.begin_scan(7_000, origin));
        assert!(!tracker.observe_ped(nearby_ped, 10.0, 200.0, 30.0, 7_000, false));

        // Seed a distant ped (> 250m) that SHOULD be evicted first when hitting MAX_KNOWN_PEDS.
        let distant_ped: EntityKey = (0x9999_0000, 99);
        assert!(!tracker.observe_ped(distant_ped, 280.0, 200.0, 30.0, 7_000, false));

        // Fill remaining slots up to MAX_KNOWN_PEDS with live nearby peds (<= 150m).
        for i in 2..MAX_KNOWN_PEDS {
            let k: EntityKey = (0x1000 + i * 0x10, i as u32);
            let _ = tracker.observe_ped(k, 80.0, 200.0, 30.0, 7_000, false);
        }
        assert_eq!(tracker.known_peds.len(), MAX_KNOWN_PEDS);

        // Observing one more ped at capacity evicts `distant_ped` (> 250m), NOT `nearby_ped`.
        let extra_1: EntityKey = (0xAAAA_0001, 1);
        let _ = tracker.observe_ped(extra_1, 90.0, 200.0, 30.0, 7_000, false);
        assert!(!tracker.known_peds.contains_key(&distant_ped));
        assert!(tracker.known_peds.contains_key(&nearby_ped));

        // Now ALL entries in `known_peds` are within 150m. Adding another ped must NOT evict
        // `nearby_ped` (or any other <= 150m live ped)!
        let extra_2: EntityKey = (0xAAAA_0002, 2);
        let _ = tracker.observe_ped(extra_2, 95.0, 200.0, 30.0, 7_000, false);
        assert!(tracker.known_peds.contains_key(&nearby_ped));
        assert!(tracker.known_peds.contains_key(&extra_1));
        assert!(tracker.known_peds.contains_key(&extra_2));
        // `nearby_ped` is still known, so observing it again is NEVER treated as a fresh close spawn.
        assert!(!tracker.observe_ped(nearby_ped, 10.0, 200.0, 30.0, 7_200, false));
    }

    #[test]
    fn hostile_group_propagation_excludes_civilians_and_allies() {
        // Synthetic group IDs per ped handle:
        // 1, 2 = Gang A (hostile)
        // 3 = Civilian group (must NEVER propagate)
        // 4 = Benign civilian in Civilian group
        // 5 = Unalerted member of Gang A (should propagate -> Gang!)
        // 6 = Player ally (rel_to_player = 0 Companion) even if same group -> must NOT propagate!
        // 7 = Unrelated bystander in Civilian group -> must NOT propagate!
        let group_of = |h: u32| -> u32 {
            match h {
                1 | 2 | 5 | 6 => 100, // Gang A
                3 | 4 | 7 => 200,     // CIVMALE
                _ => 300,
            }
        };
        let rel_between = |a: u32, b: u32| -> Option<u32> {
            if group_of(a) == group_of(b) {
                Some(REL_COMPANION)
            } else {
                Some(3) // Neutral
            }
        };

        let raw_exemplars = [
            (1u32, TargetKind::Gang),
            (2u32, TargetKind::Gang),    // duplicate of group 100 -> deduplicated
            (3u32, TargetKind::Hostile), // shares group 200 with benign civ 4 -> filtered out!
        ];
        let benign_civs = [4u32];

        let selected = select_hostile_group_exemplars(&raw_exemplars, &benign_civs, rel_between);
        assert_eq!(selected, alloc::vec![(1u32, TargetKind::Gang)]);

        // Unalerted Gang A member (rel_to_player = Neutral 3) -> propagated as Gang!
        assert_eq!(
            match_hostile_group_exemplar(5u32, Some(3), &selected, rel_between),
            Some(TargetKind::Gang)
        );
        // Player ally (rel_to_player = Companion 0 or Respect 1) -> never propagated!
        assert_eq!(
            match_hostile_group_exemplar(6u32, Some(0), &selected, rel_between),
            None
        );
        assert_eq!(
            match_hostile_group_exemplar(6u32, Some(1), &selected, rel_between),
            None
        );
        // Bystander civilian -> never propagated!
        assert_eq!(
            match_hostile_group_exemplar(7u32, Some(3), &selected, rel_between),
            None
        );
    }
}
