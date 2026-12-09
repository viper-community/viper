//! Call 911 (`viper_call_911` v0.1.0):
//! Dial 911 to dispatch real GTA VI police cruisers and armed officers (`COP`
//! relationship group) to your current location or to your map waypoint (for a
//! distraction call while robbing a store or slipping away).
//!
//! ## Behavior
//! - Calling 911 is never a crime by itself (zero wanted stars added on dial).
//! - Units spawn 80–140 m away and drive to the reported scene.
//! - On arrival (`<= 25 m`), officers dismount and inspect the area for ~9 s:
//!   - **Real Threat Present**: Any hostile/combat/armed non-cop, non-player
//!     criminal within 35 m is immediately engaged (`TASK_COMBAT_PED`) while
//!     leaving the player alone.
//!   - **Distraction / Caller Left**: If the caller is `> 35 m` from the scene
//!     (e.g. waypoint distraction or slipped away) and no threats are found,
//!     officers clear the scene with zero wanted level.
//!   - **False 911 Report**: If False Report Penalty is enabled (default On),
//!     no threats are found, and the caller is still hanging around (`< 30 m`)
//!     with 0 wanted stars, officers issue a 1-star wanted level.
//!
//! ## Default Hotkeys (rebindable in VIper Launcher -> Key Bindings)
//! - Mod Menu (`menu`): auto-assigned a free `F5`–`F12` key via `m.mod_menu(...)`
//! - `call_911`: `Alt+9` (auto-seeded into `mods/viper_call_911.toml` `[keys]`)

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::catalog::VehicleModel;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::query::Hits;
use viper::vehicle::CHEAT_TABLE;
use viper::{
    Blip, BlipType, Chord, DrivingStyle, Error, Flow, Gait, Game, Key, Mod, Model, Ped,
    RelationshipGroup, Result, ScriptHandle, Seat, TaskId, TaskKind, Vec3, Weapon,
};
use viper_rt::command::Args;
use viper_rt::config::Config;
use viper_rt::engine;
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

// -------------------------------------------------------------------------------------------------
// Constants, Menu Layout & Timing
// -------------------------------------------------------------------------------------------------

const DEFAULT_KEY_CALL_911: &str = "Alt+9";

const PAGE_MAIN: u32 = 0;

const ROW_DIAL_LOCATION: usize = 1;
const ROW_DIAL_WAYPOINT: usize = 2;
const ROW_DISMISS: usize = 3;
const ROW_FALSE_REPORT: usize = 4;
const ROW_UNITS: usize = 5;
const ROW_COOLDOWN: usize = 6;

const COOLDOWN_PRESETS_MS: [u64; 3] = [15_000, 30_000, 60_000];
const COOLDOWN_LABELS: [&str; 3] = ["15s", "30s", "60s"];
const DEFAULT_COOLDOWN_IDX: usize = 0; // 15s

const TICK_INTERVAL_MS: u64 = 500;
const MENU_REFRESH_MS: u64 = 400;

const SPAWN_MIN_DIST_M: f32 = 80.0;
const SPAWN_MAX_DIST_M: f32 = 140.0;
const ARRIVAL_RADIUS_M: f32 = 25.0;
const THREAT_SCAN_RADIUS_M: f32 = 35.0;
const FALSE_REPORT_CALLER_RADIUS_M: f32 = 30.0;
const DISTRACTION_AWAY_RADIUS_M: f32 = 35.0;

const APPROACH_TIMEOUT_MS: u64 = 30_000;
const INVESTIGATION_WINDOW_MS: u64 = 9_000;
const COMBAT_CLEAR_GRACE_MS: u64 = 6_000;
const UNIT_DESPAWN_GRACE_MS: u64 = 20_000;
const RECENT_SHOT_WINDOW_MS: u32 = 30_000;
const DRIVE_SPEED_MPS: f32 = 28.0;
const DRIVE_STOP_RADIUS_M: f32 = 16.0;
const OFFICER_AMMO: u32 = 240;

const KEY_FALSE_REPORT: &str = "call_911.false_report_penalty";
const KEY_UNITS_PER_CALL: &str = "call_911.units_per_call";
const KEY_COOLDOWN_IDX: &str = "call_911.cooldown_idx";

// -------------------------------------------------------------------------------------------------
// Verified GTA VI 1.0.2.1 Script Natives, Task IDs & Human Ped Model Hashes
// -------------------------------------------------------------------------------------------------

/// `(Handle ped1, Handle ped2) -> u32` (`game_scarlett_master.exe` RVA `0x04BCE450`):
/// how `ped1`'s relationship group treats `ped2`'s relationship group (`5 = Hate`).
const NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;
/// `(Handle ped) -> bool` (`game_scarlett_master.exe` RVA `0x04BD0A10`):
/// true when the ped archetype's species is human.
const NATIVE_IS_PED_HUMAN: u64 = 0x566D_8862_467F_F9E2;
/// `(Handle ped, i32 taskType) -> bool` (`game_scarlett_master.exe` RVA `0x044BEC30`):
/// true when `taskType` is currently active in the ped's `CQueriableInterface`.
const NATIVE_GET_IS_TASK_ACTIVE: u64 = 0x3855_BEAA_4F89_FCCE;

/// Verified GTA VI 1.0.2.1 AI combat task type IDs (`CTaskThreatResponse` & `CTaskCombatArea`).
const TASK_TYPE_THREAT_RESPONSE: i32 = 402;
const TASK_TYPE_COMBAT_AREA: i32 = 341;

const REL_COMPANION: u32 = 0;
const REL_RESPECT: u32 = 1;
const REL_LIKE: u32 = 2;
const REL_HATE: u32 = 5;

const COP_GROUP: RelationshipGroup = RelationshipGroup::from_name("COP");
const SECURITY_GROUP: RelationshipGroup = RelationshipGroup::from_name("SECURITY_GUARD");

/// Verified GTA VI 1.0.2.1 human police officer ped models (group 0 human, never animals).
const PATROL_OFFICER_MODELS: &[u64] = &[
    0x38F7_2C47_5916_5F35, // s_m_m_dirtycops_00
    0xA818_DEF9_0575_E389, // s_m_m_dirtycops_01
    0x1790_F600_F07B_321B, // s_f_m_dirtycops_00
    0xA562_4D7F_943B_F2D0, // s_m_x_aa_parkranger_00
];

/// Verified GTA VI law enforcement / security human ped models excluded from criminal scans.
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

// -------------------------------------------------------------------------------------------------
// Pure-Rust Config, State Machine & Classification (Host Unit-Tested)
// -------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Call911Config {
    false_report_penalty: bool,
    units_per_call: u8,
    cooldown_idx: usize,
}

impl Default for Call911Config {
    fn default() -> Self {
        Self {
            false_report_penalty: true,
            units_per_call: 1,
            cooldown_idx: DEFAULT_COOLDOWN_IDX,
        }
    }
}

impl Call911Config {
    fn cooldown_ms(self) -> u64 {
        COOLDOWN_PRESETS_MS[self.cooldown_idx.min(COOLDOWN_PRESETS_MS.len() - 1)]
    }

    fn cooldown_label(self) -> &'static str {
        COOLDOWN_LABELS[self.cooldown_idx.min(COOLDOWN_LABELS.len() - 1)]
    }

    fn cycle_cooldown(&mut self) {
        self.cooldown_idx = (self.cooldown_idx + 1) % COOLDOWN_PRESETS_MS.len();
    }

    fn toggle_units(&mut self) {
        self.units_per_call = if self.units_per_call >= 2 { 1 } else { 2 };
    }

    fn units_label(self) -> &'static str {
        if self.units_per_call >= 2 {
            "2 Cruisers (4 Cops)"
        } else {
            "1 Cruiser (2 Cops)"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallTarget {
    PlayerLocation,
    MapWaypoint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClearReason {
    CallerLeft,
    NothingFound,
    ThreatNeutralized,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum DispatchPhase {
    Idle,
    EnRoute {
        target_kind: CallTarget,
        scene: Vec3,
        dispatched_ms: u64,
        closest_dist_m: f32,
    },
    Investigating {
        target_kind: CallTarget,
        scene: Vec3,
        arrived_ms: u64,
    },
    EngagingCriminal {
        scene: Vec3,
        last_threat_ms: u64,
        threats_seen: u32,
    },
    FalseReport {
        scene: Vec3,
        triggered_ms: u64,
    },
    Cleared {
        scene: Vec3,
        cleared_ms: u64,
        reason: ClearReason,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DispatchAction {
    None,
    ArriveAndInvestigate,
    EngageThreat { first_contact: bool },
    TriggerFalseReport,
    ClearScene(ClearReason),
    CleanupUnits,
}

#[derive(Clone, Debug)]
struct DispatchMachine {
    phase: DispatchPhase,
    last_call_ms: Option<u64>,
}

impl Default for DispatchMachine {
    fn default() -> Self {
        Self {
            phase: DispatchPhase::Idle,
            last_call_ms: None,
        }
    }
}

impl DispatchMachine {
    fn cooldown_remaining_ms(&self, now_ms: u64, cfg: Call911Config) -> u64 {
        match self.last_call_ms {
            None => 0,
            Some(ts) => cfg.cooldown_ms().saturating_sub(now_ms.saturating_sub(ts)),
        }
    }

    fn can_dial(&self, now_ms: u64, cfg: Call911Config) -> core::result::Result<(), u64> {
        let rem = self.cooldown_remaining_ms(now_ms, cfg);
        if rem > 0 {
            Err(rem)
        } else {
            Ok(())
        }
    }

    fn start_call(&mut self, now_ms: u64, target_kind: CallTarget, scene: Vec3, initial_dist_m: f32) {
        self.last_call_ms = Some(now_ms);
        self.phase = DispatchPhase::EnRoute {
            target_kind,
            scene,
            dispatched_ms: now_ms,
            closest_dist_m: initial_dist_m,
        };
    }

    fn dismiss(&mut self) {
        self.phase = DispatchPhase::Idle;
    }

    fn scene(&self) -> Option<Vec3> {
        match self.phase {
            DispatchPhase::Idle => None,
            DispatchPhase::EnRoute { scene, .. }
            | DispatchPhase::Investigating { scene, .. }
            | DispatchPhase::EngagingCriminal { scene, .. }
            | DispatchPhase::FalseReport { scene, .. }
            | DispatchPhase::Cleared { scene, .. } => Some(scene),
        }
    }

    fn status_label(&self) -> String {
        match self.phase {
            DispatchPhase::Idle => String::from("Dispatch: Idle"),
            DispatchPhase::EnRoute { closest_dist_m, .. } => {
                format!("Dispatch: En Route ({:.0}m)", closest_dist_m.max(0.0))
            }
            DispatchPhase::Investigating { .. } => String::from("Dispatch: Investigating"),
            DispatchPhase::EngagingCriminal { .. } => String::from("Dispatch: Engaging Hostile"),
            DispatchPhase::FalseReport { .. } => String::from("Dispatch: False Report (1*)"),
            DispatchPhase::Cleared { .. } => String::from("Dispatch: Cleared"),
        }
    }

    /// Advances the dispatch lifecycle by one tick using pure inputs.
    fn step(
        &mut self,
        now_ms: u64,
        any_unit_alive: bool,
        closest_unit_dist_m: f32,
        threat_found: bool,
        caller_dist_m: f32,
        caller_wanted_level: u32,
        cfg: Call911Config,
    ) -> DispatchAction {
        match self.phase {
            DispatchPhase::Idle => DispatchAction::None,

            DispatchPhase::EnRoute {
                target_kind,
                scene,
                dispatched_ms,
                ..
            } => {
                if !any_unit_alive {
                    self.phase = DispatchPhase::Idle;
                    return DispatchAction::CleanupUnits;
                }
                let elapsed = now_ms.saturating_sub(dispatched_ms);
                if closest_unit_dist_m <= ARRIVAL_RADIUS_M || elapsed >= APPROACH_TIMEOUT_MS {
                    self.phase = DispatchPhase::Investigating {
                        target_kind,
                        scene,
                        arrived_ms: now_ms,
                    };
                    return DispatchAction::ArriveAndInvestigate;
                }
                self.phase = DispatchPhase::EnRoute {
                    target_kind,
                    scene,
                    dispatched_ms,
                    closest_dist_m: closest_unit_dist_m,
                };
                DispatchAction::None
            }

            DispatchPhase::Investigating {
                scene, arrived_ms, ..
            } => {
                if !any_unit_alive {
                    self.phase = DispatchPhase::Idle;
                    return DispatchAction::CleanupUnits;
                }
                if threat_found {
                    self.phase = DispatchPhase::EngagingCriminal {
                        scene,
                        last_threat_ms: now_ms,
                        threats_seen: 1,
                    };
                    return DispatchAction::EngageThreat {
                        first_contact: true,
                    };
                }
                if now_ms.saturating_sub(arrived_ms) >= INVESTIGATION_WINDOW_MS {
                    if cfg.false_report_penalty
                        && caller_dist_m < FALSE_REPORT_CALLER_RADIUS_M
                        && caller_wanted_level == 0
                    {
                        self.phase = DispatchPhase::FalseReport {
                            scene,
                            triggered_ms: now_ms,
                        };
                        return DispatchAction::TriggerFalseReport;
                    }
                    let reason = if caller_dist_m > DISTRACTION_AWAY_RADIUS_M {
                        ClearReason::CallerLeft
                    } else {
                        ClearReason::NothingFound
                    };
                    self.phase = DispatchPhase::Cleared {
                        scene,
                        cleared_ms: now_ms,
                        reason,
                    };
                    return DispatchAction::ClearScene(reason);
                }
                DispatchAction::None
            }

            DispatchPhase::EngagingCriminal {
                scene,
                last_threat_ms,
                threats_seen,
            } => {
                if !any_unit_alive {
                    self.phase = DispatchPhase::Idle;
                    return DispatchAction::CleanupUnits;
                }
                if threat_found {
                    self.phase = DispatchPhase::EngagingCriminal {
                        scene,
                        last_threat_ms: now_ms,
                        threats_seen: threats_seen.saturating_add(1),
                    };
                    return DispatchAction::EngageThreat {
                        first_contact: false,
                    };
                }
                if now_ms.saturating_sub(last_threat_ms) >= COMBAT_CLEAR_GRACE_MS {
                    self.phase = DispatchPhase::Cleared {
                        scene,
                        cleared_ms: now_ms,
                        reason: ClearReason::ThreatNeutralized,
                    };
                    return DispatchAction::ClearScene(ClearReason::ThreatNeutralized);
                }
                DispatchAction::None
            }

            DispatchPhase::FalseReport { triggered_ms, .. } => {
                if !any_unit_alive || now_ms.saturating_sub(triggered_ms) >= UNIT_DESPAWN_GRACE_MS {
                    self.phase = DispatchPhase::Idle;
                    return DispatchAction::CleanupUnits;
                }
                DispatchAction::None
            }

            DispatchPhase::Cleared { cleared_ms, .. } => {
                if !any_unit_alive || now_ms.saturating_sub(cleared_ms) >= UNIT_DESPAWN_GRACE_MS {
                    self.phase = DispatchPhase::Idle;
                    return DispatchAction::CleanupUnits;
                }
                DispatchAction::None
            }
        }
    }
}

/// Pure threat evaluation for a nearby human ped at the reported scene.
#[derive(Clone, Copy, Debug)]
struct ThreatSignals {
    is_player: bool,
    is_dispatched_officer: bool,
    is_alive: bool,
    is_human: bool,
    is_leo_model: bool,
    friendly_to_cops: bool,
    in_combat_task: bool,
    hates_player: bool,
    fired_recently: bool,
    is_armed: bool,
}

fn is_criminal_threat(s: ThreatSignals) -> bool {
    if s.is_player
        || s.is_dispatched_officer
        || !s.is_alive
        || !s.is_human
        || s.is_leo_model
        || s.friendly_to_cops
    {
        return false;
    }
    s.in_combat_task || s.hates_player || s.fired_recently || s.is_armed
}

// -------------------------------------------------------------------------------------------------
// Police Cruiser Catalog Classification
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

fn any_substr(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn any_word(haystack: &str, words: &[&str]) -> bool {
    words.iter().any(|w| has_word(haystack, w))
}

fn is_non_road_car(label: &str) -> bool {
    let n = label.to_ascii_lowercase();
    any_substr(
        &n,
        &[
            "boat", "predator", "dinghy", "speeder", "seashark", "jetmax", "marquis", "tropic",
            "yacht", "submersible", "airboat", "fanboat", "ferry", "barge", "kayak", "canoe",
            "jetski", "tug", "vessel", "ship", "maverick", "buzzard", "frogger", "valkyrie",
            "savage", "annihilator", "cargobob", "hunter", "sparrow", "conada", "hydra", "lazer",
            "helicopter", "aircraft", "airplane", "seaplane", "blimp", "bike", "motorcycle",
            "motorbike", "quad", "atv", "bicycle", "train", "tram", "trailer", "prison bus",
            "pbus", "bus",
        ],
    ) || any_word(&n, &["heli", "jet", "plane", "sub", "bmx"])
}

fn classify_police_cruiser(label: &str) -> bool {
    let n = label.to_ascii_lowercase();
    if n.trim().is_empty() || is_non_road_car(&n) {
        return false;
    }
    const EXCLUDE_SUBSTRS: &[&str] = &[
        "hellfire", "spitfire", "firebolt", "firebird", "wildfire", "crossfire",
        "flamingo", "balloon", "umbrella", "traffic light", "statue",
    ];
    if any_substr(&n, EXCLUDE_SUBSTRS)
        || any_word(&n, &["prop", "dummy", "cone", "crate", "barrel", "bench", "shell"])
    {
        return false;
    }
    any_substr(
        &n,
        &[
            "police",
            "vcpd",
            "lspd",
            "lcpd",
            "unmarked",
            "interceptor",
            "highway patrol",
            "state trooper",
            "trooper",
            "patrol car",
            "patrol suv",
            "patrol cruiser",
            "police cruiser",
            "sheriff",
            "park ranger",
            "pranger",
            "deputy",
            "vcso",
            "lcso",
            "bcso",
            "lssd",
        ],
    ) || any_word(&n, &["police", "vcpd", "lspd", "lcpd", "cop", "patrol"])
}

fn pick_police_cruiser(g: &Game<'_>, salt: u64) -> (Model, String) {
    let mut cruisers: Vec<VehicleModel> = g
        .vehicle_models()
        .into_iter()
        .filter(|vm| classify_police_cruiser(&vm.label()))
        .collect();
    cruisers.sort_by(|a, b| {
        a.label()
            .to_ascii_lowercase()
            .cmp(&b.label().to_ascii_lowercase())
    });
    if !cruisers.is_empty() {
        let pick = &cruisers[(salt as usize) % cruisers.len()];
        return (pick.model, pick.label());
    }
    (CHEAT_TABLE[0], String::from("Police Cruiser"))
}

// -------------------------------------------------------------------------------------------------
// VIper Launcher Key Bindings TOML Seeding
// -------------------------------------------------------------------------------------------------

/// Seeds `keys.call_911 = "Alt+9"` into `mods/viper_call_911.toml` if not already configured.
/// Never overwrites user-configured keybindings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    if cfg.get("keys.call_911").is_none() {
        cfg.set("keys.call_911", DEFAULT_KEY_CALL_911);
        Some(cfg.to_toml())
    } else {
        None
    }
}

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

fn seed_keybindings_in_dir(base_dir: &[u16]) {
    if base_dir.is_empty() {
        return;
    }
    let mods_dir = sys::WidePath::join(&[base_dir], "mods");
    if sys::file_attributes(&mods_dir).is_none() {
        return;
    }
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_call_911.toml");
    let existing = sys::read_file(&toml_path, 64 * 1024)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    if let Some(updated) = seed_missing_keybindings_toml(&existing) {
        let _ = sys::write_file_atomic(&toml_path, updated.as_bytes());
    }
}

fn ensure_launcher_keybindings_seeded() {
    let dir = sys::exe_dir();
    if dir.is_empty() {
        return;
    }
    seed_keybindings_in_dir(&dir);
    if let Some(parent) = parent_wide_dir(&dir) {
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_call_911.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// -------------------------------------------------------------------------------------------------
// Live Runtime State & Persistence
// -------------------------------------------------------------------------------------------------

struct DispatchedUnit {
    vehicle: Option<ScriptHandle>,
    officers: Vec<ScriptHandle>,
    blips: Vec<Blip>,
    dismounted: bool,
}

struct Call911State {
    config: Call911Config,
    machine: DispatchMachine,
    units: Vec<DispatchedUnit>,
    scene_blip: Option<Blip>,
    tick_task: Option<TaskId>,
    rng_state: u64,
    dispatch_generation: u64,
}

impl Default for Call911State {
    fn default() -> Self {
        Self {
            config: Call911Config::default(),
            machine: DispatchMachine::default(),
            units: Vec::new(),
            scene_blip: None,
            tick_task: None,
            rng_state: 0x3931_3144_4953_5041,
            dispatch_generation: 0,
        }
    }
}

impl Call911State {
    fn next_rand(&mut self, salt: u64) -> u64 {
        let mut x = self.rng_state ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x.wrapping_add(0x6A09_E667_F3BC_C909);
        self.rng_state
    }
}

type SharedState = Rc<RefCell<Call911State>>;

fn load_config(g: &Game<'_>, state: &SharedState) {
    let store = g.store();
    let mut st = state.borrow_mut();
    if let Some(v) = store.get_bool(KEY_FALSE_REPORT) {
        st.config.false_report_penalty = v;
    }
    if let Some(v) = store.get_i64(KEY_UNITS_PER_CALL) {
        st.config.units_per_call = if v >= 2 { 2 } else { 1 };
    }
    if let Some(idx) = store.get_i64(KEY_COOLDOWN_IDX) {
        if (0..COOLDOWN_PRESETS_MS.len() as i64).contains(&idx) {
            st.config.cooldown_idx = idx as usize;
        }
    }
}

fn save_config(g: &Game<'_>, cfg: Call911Config) {
    let store = g.store();
    let _ = store.set(KEY_FALSE_REPORT, cfg.false_report_penalty);
    let _ = store.set(KEY_UNITS_PER_CALL, cfg.units_per_call as i64);
    let _ = store.set(KEY_COOLDOWN_IDX, cfg.cooldown_idx as i64);
    if let Err(e) = store.save() {
        viper::log!("call-911: failed to save settings: {e}");
    }
}

// -------------------------------------------------------------------------------------------------
// Registration
// -------------------------------------------------------------------------------------------------

fn register(m: &mut Mod) {
    m.author("VIper Community")
        .description("Dial 911 to dispatch police to your location or map waypoint");

    let state: SharedState = Rc::new(RefCell::new(Call911State::default()));

    // On world start: seed default Alt+9 keybinding in TOML and load persisted settings.
    let st_start = state.clone();
    m.on_start(move |g| {
        ensure_launcher_keybindings_seeded();
        load_config(g, &st_start);
        Ok(())
    });

    // Standardized Mod Menu (auto-assigned free F5–F12 key by VIper Launcher).
    m.mod_menu(Call911Menu::new(state.clone()));

    // Primary hotkey: Alt+9 dials 911 to player's current location.
    let st_call = state.clone();
    m.action("call_911", Chord::new(Key::D9).alt(), move |g| {
        dial_911(g, &st_call, CallTarget::PlayerLocation)
    });

    // Clean hot-reload / unload cleanup.
    let st_unload = state;
    m.on_unload(move |g| {
        cleanup_dispatch(g, &st_unload, false);
        Ok(())
    });
}

// -------------------------------------------------------------------------------------------------
// Verified Native & Geometry Helpers
// -------------------------------------------------------------------------------------------------

fn ped_relationship_to(g: &Game<'_>, ped: &Ped<'_>, other: &Ped<'_>) -> Option<u32> {
    let h1 = ped.handle().ok()?;
    let h2 = other.handle().ok()?;
    let mut a = Args::new();
    a.handle(h1).handle(h2);
    // SAFETY: Verified GTA VI 1.0.2.1 native `GET_RELATIONSHIP_BETWEEN_PEDS` `(Handle, Handle) -> u32`.
    unsafe { g.call_by_hash(NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS, &a, 1) }.map(|r| r.u32())
}

fn is_ped_human(g: &Game<'_>, ped: &Ped<'_>) -> bool {
    let Ok(h) = ped.handle() else { return false };
    let mut a = Args::new();
    a.handle(h);
    // SAFETY: Verified GTA VI 1.0.2.1 native `IS_PED_HUMAN` `(Handle) -> bool`.
    unsafe { g.call_by_hash(NATIVE_IS_PED_HUMAN, &a, 1) }
        .map(|r| r.bool())
        .unwrap_or(true)
}

fn is_ped_in_combat(g: &Game<'_>, ped: &Ped<'_>) -> bool {
    if let Ok(h) = ped.handle() {
        for task_id in [TASK_TYPE_THREAT_RESPONSE, TASK_TYPE_COMBAT_AREA] {
            let mut a = Args::new();
            a.handle(h).i32(task_id);
            // SAFETY: Verified GTA VI 1.0.2.1 native `GET_IS_TASK_ACTIVE` `(Handle, i32) -> bool`.
            if unsafe { g.call_by_hash(NATIVE_GET_IS_TASK_ACTIVE, &a, 1) }.is_some_and(|r| r.bool())
            {
                return true;
            }
        }
    }
    ped.task_of(TaskKind::FIGHT)
        .is_ok_and(|t| t.status(g).is_active())
        || ped
            .task_of(TaskKind::SHOOT)
            .is_ok_and(|t| t.status(g).is_active())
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

fn heading_toward(from: Vec3, to: Vec3) -> f32 {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    approx_atan2(-dx, dy)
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

fn approx_atan2(y: f32, x: f32) -> f32 {
    let ax = if x < 0.0 { -x } else { x };
    let ay = if y < 0.0 { -y } else { y };
    if ax < 1e-6 && ay < 1e-6 {
        return 0.0;
    }
    let (a, base) = if ax >= ay {
        (ay / ax, 0.0)
    } else {
        (ax / ay, core::f32::consts::FRAC_PI_2)
    };
    let s = a * a;
    let mut r = ((-0.046_496_474 * s + 0.159_314_22) * s - 0.327_622_76) * s * a + a;
    if ay > ax {
        r = base - r;
    }
    if x < 0.0 {
        r = core::f32::consts::PI - r;
    }
    if y < 0.0 {
        -r
    } else {
        r
    }
}

fn pick_service_pistol(g: &Game<'_>) -> Option<Weapon> {
    let weapons = g.weapons();
    for w in &weapons {
        let name = w.name.to_ascii_lowercase();
        if name.contains("pistol") && !name.contains("flare") && !name.contains("stun") {
            return Some(w.weapon);
        }
    }
    for w in &weapons {
        let group = w.group.to_ascii_lowercase();
        if group.contains("pistol") {
            return Some(w.weapon);
        }
    }
    weapons.first().map(|w| w.weapon)
}

fn resolve_cop_group(g: &Game<'_>) -> Option<RelationshipGroup> {
    if g.has_relationship_group(COP_GROUP) {
        Some(COP_GROUP)
    } else if g.has_relationship_group(SECURITY_GROUP) {
        Some(SECURITY_GROUP)
    } else {
        None
    }
}

// -------------------------------------------------------------------------------------------------
// Dispatch Spawning, Tick Lifecycle & Cleanup
// -------------------------------------------------------------------------------------------------

fn dial_911(g: &Game<'_>, state: &SharedState, target_kind: CallTarget) -> Result<()> {
    let me = g.player()?;
    if !me.is_alive() {
        return Ok(());
    }
    let my_pos = me.position()?;
    let my_heading = me.heading().unwrap_or(0.0);
    let now = g.now_ms();

    // Check cooldown before clearing anything.
    {
        let st = state.borrow();
        if let Err(rem_ms) = st.machine.can_dial(now, st.config) {
            let secs = (rem_ms + 999) / 1000;
            let _ = g.notify(&format!(
                "911 Dispatch: Lines busy — wait {secs}s before calling again."
            ));
            return Ok(());
        }
    }

    // Resolve target scene coordinates.
    let scene = match target_kind {
        CallTarget::PlayerLocation => my_pos,
        CallTarget::MapWaypoint => {
            let Some((wx, wy)) = g.waypoint() else {
                let _ = g.notify(
                    "911 Dispatch: Set a map waypoint first to place a distraction call.",
                );
                return Ok(());
            };
            let wz = resolve_ground_z(g, wx, wy, my_pos.z);
            Vec3::new(wx, wy, wz)
        }
    };

    // Clean up any previous dispatch units before starting a new call.
    cleanup_dispatch(g, state, false);

    let (unit_count, generation, r1, r2) = {
        let mut st = state.borrow_mut();
        st.dispatch_generation = st.dispatch_generation.wrapping_add(1);
        let gen_id = st.dispatch_generation;
        let r1 = st.next_rand(now);
        let r2 = st.next_rand(r1);
        let count = st.config.units_per_call.clamp(1, 2) as usize;
        st.machine.start_call(now, target_kind, scene, 110.0);
        (count, gen_id, r1, r2)
    };

    // Add reported scene area blip on the map.
    if let Ok(ab) = g.add_radius_blip(BlipType::RADIUS, scene, ARRIVAL_RADIUS_M) {
        let _ = g.set_blip_style(ab, BlipType::BLUE, true);
        let _ = g.set_blip_name(ab, "911 Reported Scene");
        state.borrow_mut().scene_blip = Some(ab);
    }

    let target_desc = match target_kind {
        CallTarget::PlayerLocation => "your location",
        CallTarget::MapWaypoint => "reported waypoint",
    };
    let unit_str = if unit_count > 1 { "2 units" } else { "Unit" };
    let _ = g.notify(&format!(
        "911 Dispatch: {unit_str} en route to {target_desc}..."
    ));
    let _ = g.subtitle(
        &format!("911 Dispatch: {unit_str} responding to {target_desc}."),
        4000,
    );

    // Spawn 1 or 2 police cruisers 80–140m from the reported scene.
    for unit_idx in 0..unit_count {
        let salt = r1
            .wrapping_add((unit_idx as u64).wrapping_mul(0x517C_C1B7_2722_0A95))
            ^ r2;
        let span = SPAWN_MAX_DIST_M - SPAWN_MIN_DIST_M;
        let dist = SPAWN_MIN_DIST_M + ((salt % 100) as f32 / 100.0) * span;
        let base_angle = my_heading
            + core::f32::consts::PI
            + if unit_idx == 0 { -0.35 } else { 0.55 };
        let jitter = (((salt >> 8) % 80) as f32 - 40.0) * (core::f32::consts::PI / 180.0);
        let angle = base_angle + jitter;

        let sx = scene.x - approx_sin(angle) * dist;
        let sy = scene.y + approx_cos(angle) * dist;
        let sz = resolve_ground_z(g, sx, sy, scene.z);
        let spawn_pos = Vec3::new(sx, sy, sz);
        let heading = heading_toward(spawn_pos, scene);

        let (cruiser_model, _cruiser_label) = pick_police_cruiser(g, salt);
        let officer_model_1 =
            Model::from_hash(PATROL_OFFICER_MODELS[(salt as usize) % PATROL_OFFICER_MODELS.len()]);
        let officer_model_2 = Model::from_hash(
            PATROL_OFFICER_MODELS[((salt as usize) + 1) % PATROL_OFFICER_MODELS.len()],
        );

        let st_seq_1 = state.clone();
        let st_seq_2 = state.clone();
        let veh_slot: Rc<RefCell<Option<ScriptHandle>>> = Rc::new(RefCell::new(None));
        let veh_slot_2 = veh_slot.clone();

        g.sequence("call_911_spawn_unit")
            .then(move |g| {
                if st_seq_1.borrow().dispatch_generation != generation {
                    return Ok(());
                }
                let mut ready = g.request_model(cruiser_model)?;
                ready &= g.request_model(officer_model_1)?;
                ready &= g.request_model(officer_model_2)?;
                if !ready {
                    return Err(Error::ModelStreaming);
                }
                if let Ok(car) = g.spawn_vehicle(cruiser_model, spawn_pos, heading) {
                    *veh_slot.borrow_mut() = car.handle().ok();
                }
                Ok(())
            })
            .wait(350)
            .then(move |g| {
                if st_seq_2.borrow().dispatch_generation != generation {
                    // Cancelled before finish — delete vehicle if spawned.
                    if let Some(vh) = *veh_slot_2.borrow() {
                        if let Some(v) = g.vehicle_from_handle(vh) {
                            let _ = v.entity().delete();
                        }
                    }
                    let _ = g.release_model(cruiser_model);
                    let _ = g.release_model(officer_model_1);
                    let _ = g.release_model(officer_model_2);
                    return Ok(());
                }

                let veh_h = *veh_slot_2.borrow();
                let veh = veh_h.and_then(|h| g.vehicle_from_handle(h));
                let mut blips = Vec::new();
                if let Some(ref v) = veh {
                    let _ = v.repair();
                    let _ = v.set_engine_on(true, true, false);
                    if let Ok(b) = g.add_blip_on_vehicle(BlipType::CAR, v) {
                        let _ = g.set_blip_style(b, BlipType::BLUE, true);
                        let _ = g.set_blip_style(b, BlipType::FLASH, true);
                        let _ = g.set_blip_name(b, "911 Police Unit");
                        blips.push(b);
                    }
                }

                let cop_group = resolve_cop_group(g);
                let pistol = pick_service_pistol(g);
                let models = [officer_model_1, officer_model_2];
                let mut officers = Vec::new();

                for (i, &om) in models.iter().enumerate() {
                    let side = if i == 0 { 2.4 } else { -2.4 };
                    let at = Vec3::new(spawn_pos.x + side, spawn_pos.y, spawn_pos.z);
                    if let Ok(officer) = g.spawn_ped(om, at, heading) {
                        if let Some(grp) = cop_group {
                            let _ = officer.set_relationship_group(grp);
                        }
                        let _ = officer.set_max_health(250);
                        let _ = officer.set_health(250);
                        let _ = officer.set_accuracy(75);
                        if let Some(w) = pistol {
                            let _ = g.give_weapon(&officer, w, OFFICER_AMMO);
                        }
                        if let Some(ref v) = veh {
                            let seat = if i == 0 {
                                Seat::Driver
                            } else {
                                Seat::Passenger(0)
                            };
                            let _ = officer.put_in_vehicle(v, seat);
                        } else {
                            let _ = officer.go_to(scene, Gait::Run);
                        }
                        if let Ok(oh) = officer.handle() {
                            if veh.is_none() {
                                if let Ok(b) = g.add_blip_on_ped(BlipType::LOCATION, &officer) {
                                    let _ = g.set_blip_style(b, BlipType::BLUE, true);
                                    let _ = g.set_blip_name(b, "911 Officer");
                                    blips.push(b);
                                }
                            }
                            officers.push(oh);
                        }
                    }
                }

                let _ = g.release_model(cruiser_model);
                let _ = g.release_model(officer_model_1);
                let _ = g.release_model(officer_model_2);

                if let (Some(ref v), Some(&drv_h)) = (&veh, officers.first()) {
                    if let Some(driver) = g.ped_from_handle(drv_h) {
                        let _ = driver.drive_to(
                            v,
                            scene,
                            DRIVE_SPEED_MPS,
                            DrivingStyle::NORMAL,
                            DRIVE_STOP_RADIUS_M,
                        );
                    }
                }

                if !officers.is_empty() || veh_h.is_some() {
                    st_seq_2.borrow_mut().units.push(DispatchedUnit {
                        vehicle: veh_h,
                        officers,
                        blips,
                        dismounted: veh.is_none(),
                    });
                }

                Ok(())
            })
            .start();
    }

    ensure_dispatch_watcher(g, state);
    Ok(())
}

fn ensure_dispatch_watcher(g: &Game<'_>, state: &SharedState) {
    if state.borrow().tick_task.is_some() {
        return;
    }
    let st = state.clone();
    let id = g.every(TICK_INTERVAL_MS, move |g| tick_dispatch(g, &st));
    state.borrow_mut().tick_task = Some(id);
}

fn collect_officer_handles(state: &SharedState) -> Vec<ScriptHandle> {
    let st = state.borrow();
    let mut out = Vec::new();
    for u in &st.units {
        out.extend_from_slice(&u.officers);
    }
    out
}

/// Scans within `THREAT_SCAN_RADIUS_M` of `scene` for the closest active criminal threat.
fn find_nearest_criminal(
    g: &Game<'_>,
    scene: Vec3,
    officer_handles: &[ScriptHandle],
    now_ms: u64,
) -> Option<ScriptHandle> {
    let me = g.player().ok()?;
    let my_addr = me.address();
    let sample_officer = officer_handles
        .iter()
        .find_map(|&h| g.ped_from_handle(h).filter(|p| p.is_alive()));

    let mut best: Option<(f32, ScriptHandle)> = None;
    for ped in g.peds() {
        let addr = ped.address();
        let Ok(pos) = ped.position() else { continue };
        let dist = pos.distance(scene);
        if dist > THREAT_SCAN_RADIUS_M {
            continue;
        }
        let Ok(h) = ped.handle() else { continue };
        let is_dispatched_officer = officer_handles.contains(&h);
        let alive = ped.is_alive() && !ped.death_state().is_ok_and(|d| d.is_dead());
        if !alive || addr == my_addr || is_dispatched_officer {
            continue;
        }

        let is_human = is_ped_human(g, &ped);
        let model_hash = ped.entity().model().map(|m| m.hash()).unwrap_or(0);
        let is_leo_model = LEO_MODEL_HASHES.contains(&model_hash);
        let friendly_to_cops = sample_officer
            .as_ref()
            .and_then(|cop| ped_relationship_to(g, cop, &ped))
            .is_some_and(|rel| matches!(rel, REL_COMPANION | REL_RESPECT | REL_LIKE));
        let in_combat_task = is_ped_in_combat(g, &ped);
        let hates_player = ped_relationship_to(g, &ped, &me) == Some(REL_HATE);
        let last_fired = ped.last_fired_ms().unwrap_or(0);
        let fired_recently =
            last_fired != 0 && (now_ms as u32).wrapping_sub(last_fired) <= RECENT_SHOT_WINDOW_MS;
        let is_armed = ped.is_armed().unwrap_or(false);

        let signals = ThreatSignals {
            is_player: false,
            is_dispatched_officer: false,
            is_alive: alive,
            is_human,
            is_leo_model,
            friendly_to_cops,
            in_combat_task,
            hates_player,
            fired_recently,
            is_armed,
        };

        if is_criminal_threat(signals) {
            if best.is_none_or(|(d, _)| dist < d) {
                best = Some((dist, h));
            }
        }
    }

    best.map(|(_, h)| h)
}

fn order_units_dismount_and_inspect(g: &Game<'_>, state: &SharedState, scene: Vec3) {
    let mut dismount_pairs: Vec<(Option<ScriptHandle>, Vec<ScriptHandle>)> = Vec::new();
    {
        let mut st = state.borrow_mut();
        for unit in &mut st.units {
            if !unit.dismounted {
                unit.dismounted = true;
                dismount_pairs.push((unit.vehicle, unit.officers.clone()));
            }
        }
    }

    for (veh_h, officers) in dismount_pairs {
        if let Some(vh) = veh_h {
            if let Some(v) = g.vehicle_from_handle(vh) {
                let _ = v.entity().set_velocity(Vec3::new(0.0, 0.0, 0.0));
                for &oh in &officers {
                    if let Some(p) = g.ped_from_handle(oh) {
                        if p.vehicle().ok().flatten().is_some() {
                            let _ = p.leave_vehicle(&v);
                        }
                    }
                }
            }
        }
    }

    // After short dismount delay, have officers walk toward the reported scene to inspect it.
    let st_inspect = state.clone();
    g.after(1200, move |g| {
        let officers = collect_officer_handles(&st_inspect);
        for (i, oh) in officers.into_iter().enumerate() {
            if let Some(p) = g.ped_from_handle(oh) {
                if p.is_alive() {
                    let offset_x = if i % 2 == 0 { 2.5 } else { -2.5 };
                    let offset_y = if i < 2 { 2.0 } else { -2.0 };
                    let pt = Vec3::new(scene.x + offset_x, scene.y + offset_y, scene.z);
                    let _ = p.go_to(pt, Gait::Run);
                }
            }
        }
        Ok(())
    });
}

fn order_officers_engage(g: &Game<'_>, officer_handles: &[ScriptHandle], target_h: ScriptHandle) {
    let Some(target) = g.ped_from_handle(target_h) else {
        return;
    };
    for &oh in officer_handles {
        let Some(p) = g.ped_from_handle(oh) else {
            continue;
        };
        if !p.is_alive() {
            continue;
        }
        if let Ok(Some(v)) = p.vehicle() {
            let _ = p.leave_vehicle(&v);
        }
        let fighting = p
            .task_of(TaskKind::FIGHT)
            .is_ok_and(|t| t.status(g).is_active());
        if !fighting {
            let _ = p.fight(&target);
        }
    }
}

fn order_officers_depart(g: &Game<'_>, state: &SharedState) {
    let units_snapshot: Vec<(Option<ScriptHandle>, Vec<ScriptHandle>)> = {
        let st = state.borrow();
        st.units
            .iter()
            .map(|u| (u.vehicle, u.officers.clone()))
            .collect()
    };

    for (veh_h, officers) in units_snapshot {
        for &oh in &officers {
            if let Some(p) = g.ped_from_handle(oh) {
                if !p.is_alive() {
                    continue;
                }
                if let Some(vh) = veh_h {
                    if let Some(v) = g.vehicle_from_handle(vh) {
                        if p.vehicle().ok().flatten().is_some() {
                            let _ = p.cruise(&v, 20.0, DrivingStyle::NORMAL);
                            continue;
                        }
                    }
                }
                let _ = p.wander();
            }
        }
    }
}

fn tick_dispatch(g: &Game<'_>, state: &SharedState) -> Result<Flow> {
    let now = g.now_ms();
    let (phase, cfg, unit_count) = {
        let st = state.borrow();
        (st.machine.phase, st.config, st.units.len())
    };

    if matches!(phase, DispatchPhase::Idle) {
        state.borrow_mut().tick_task = None;
        return Ok(Flow::Stop);
    }

    // While spawn sequences are still streaming in models (first few seconds), wait patiently.
    if unit_count == 0 {
        if let DispatchPhase::EnRoute { dispatched_ms, .. } = phase {
            if now.saturating_sub(dispatched_ms) < 8_000 {
                return Ok(Flow::Continue);
            }
        }
    }

    let scene = match state.borrow().machine.scene() {
        Some(s) => s,
        None => {
            state.borrow_mut().tick_task = None;
            return Ok(Flow::Stop);
        }
    };

    // Measure closest live unit distance to scene.
    let mut any_unit_alive = false;
    let mut closest_dist = f32::MAX;
    {
        let st = state.borrow();
        for unit in &st.units {
            let mut unit_alive = false;
            for &oh in &unit.officers {
                if let Some(p) = g.ped_from_handle(oh) {
                    if p.is_alive() && !p.death_state().is_ok_and(|d| d.is_dead()) {
                        unit_alive = true;
                        if let Ok(pos) = p.position() {
                            closest_dist = closest_dist.min(pos.distance(scene));
                        }
                    }
                }
            }
            if unit_alive {
                any_unit_alive = true;
                if let Some(vh) = unit.vehicle {
                    if let Some(v) = g.vehicle_from_handle(vh) {
                        if let Ok(pos) = v.position() {
                            closest_dist = closest_dist.min(pos.distance(scene));
                        }
                    }
                }
            }
        }
    }

    let officer_handles = collect_officer_handles(state);

    // Scan for criminals only once on scene (Investigating or EngagingCriminal).
    let nearest_criminal = match phase {
        DispatchPhase::Investigating { .. } | DispatchPhase::EngagingCriminal { .. } => {
            find_nearest_criminal(g, scene, &officer_handles, now)
        }
        _ => None,
    };

    let (caller_dist, caller_wanted) = match g.player() {
        Ok(me) => (
            me.position().map(|p| p.distance(scene)).unwrap_or(f32::MAX),
            me.wanted_level().unwrap_or(0),
        ),
        Err(_) => (f32::MAX, 0),
    };

    let action = state.borrow_mut().machine.step(
        now,
        any_unit_alive,
        closest_dist,
        nearest_criminal.is_some(),
        caller_dist,
        caller_wanted,
        cfg,
    );

    match action {
        DispatchAction::None => {}
        DispatchAction::ArriveAndInvestigate => {
            let _ = g.notify("911 Dispatch: Police arrived on scene — inspecting area...");
            order_units_dismount_and_inspect(g, state, scene);
        }
        DispatchAction::EngageThreat { first_contact } => {
            if first_contact {
                let _ = g.notify("911 Dispatch: Hostile suspect spotted — officers engaging!");
            }
            if let Some(target_h) = nearest_criminal {
                order_officers_engage(g, &officer_handles, target_h);
            }
        }
        DispatchAction::TriggerFalseReport => {
            if let Ok(me) = g.player() {
                let _ = me.set_wanted_level(1);
            }
            let _ = g.notify("False 911 report! Officers issued a 1-star wanted level.");
            let _ = g.subtitle(
                "False 911 report! Officers issued a 1-star wanted level.",
                5000,
            );
        }
        DispatchAction::ClearScene(reason) => {
            let msg = match reason {
                ClearReason::CallerLeft => {
                    "911 Dispatch: Nothing found at scene — units clearing."
                }
                ClearReason::NothingFound => {
                    "911 Dispatch: Scene inspected, no threats found — units clearing."
                }
                ClearReason::ThreatNeutralized => {
                    "911 Dispatch: Area secured — officers clearing scene."
                }
            };
            let _ = g.notify(msg);
            if let Some(sb) = state.borrow_mut().scene_blip.take() {
                let _ = g.remove_blip(sb);
            }
            order_officers_depart(g, state);
        }
        DispatchAction::CleanupUnits => {
            cleanup_dispatch(g, state, false);
            return Ok(Flow::Stop);
        }
    }

    Ok(Flow::Continue)
}

fn cleanup_dispatch(g: &Game<'_>, state: &SharedState, notify: bool) {
    let (units, scene_blip, task_id) = {
        let mut st = state.borrow_mut();
        st.dispatch_generation = st.dispatch_generation.wrapping_add(1);
        st.machine.dismiss();
        (
            core::mem::take(&mut st.units),
            st.scene_blip.take(),
            st.tick_task.take(),
        )
    };

    if let Some(id) = task_id {
        g.cancel(id);
    }
    if let Some(b) = scene_blip {
        let _ = g.remove_blip(b);
    }
    for unit in units {
        for b in unit.blips {
            let _ = g.remove_blip(b);
        }
        for oh in unit.officers {
            if let Some(p) = g.ped_from_handle(oh) {
                let _ = p.entity().delete();
            }
        }
        if let Some(vh) = unit.vehicle {
            if let Some(v) = g.vehicle_from_handle(vh) {
                let _ = v.entity().delete();
            }
        }
    }

    if notify {
        let _ = g.notify("911 Dispatch: Active dispatch dismissed.");
    }
}

// -------------------------------------------------------------------------------------------------
// Standardized Mod Menu (`Call 911 v0.1.0`)
// -------------------------------------------------------------------------------------------------

struct Call911Menu {
    state: SharedState,
    last_refresh_ms: u64,
}

impl Call911Menu {
    fn new(state: SharedState) -> Self {
        Self {
            state,
            last_refresh_ms: 0,
        }
    }

    fn build_rows(&self) -> Vec<Row> {
        let st = self.state.borrow();
        let cfg = st.config;
        let status = st.machine.status_label();
        let active_units = st.units.len();
        let status_detail = if active_units > 0 {
            format!("{active_units} unit(s)")
        } else {
            String::from("Ready")
        };

        vec![
            Row::action(status)
                .detail(status_detail)
                .description("Live 911 dispatch lifecycle status."),
            Row::action("Dial 911 (My Location)")
                .detail("Alt+9")
                .description("Dispatch police to your current coordinates (no wanted stars for calling)."),
            Row::action("Dial 911 (Map Waypoint - Distraction)")
                .detail("GPS")
                .description("Lure police to your map waypoint while you slip away or rob a store."),
            Row::action("Dismiss Active Dispatch")
                .detail(if active_units > 0 { "Active" } else { "None" })
                .description("Cleanly cancel and remove all currently dispatched 911 units."),
            Row::toggle("False Report Penalty (1-Star)", cfg.false_report_penalty)
                .description("If On, staying at the scene with no criminals after inspection triggers a 1-star wanted level."),
            Row::action("Units Per Call")
                .detail(cfg.units_label())
                .description("Number of police cruisers and officers dispatched per 911 call."),
            Row::action("Call Cooldown")
                .detail(cfg.cooldown_label())
                .description("Minimum cooldown between 911 dispatch calls."),
        ]
    }
}

impl MenuHandler for Call911Menu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        load_config(g, &self.state);
        self.last_refresh_ms = g.now_ms();
        Ok(Page::new(PAGE_MAIN, "Call 911 v0.1.0", self.build_rows()))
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
            ROW_DIAL_LOCATION => {
                dial_911(g, &self.state, CallTarget::PlayerLocation)?;
            }
            ROW_DIAL_WAYPOINT => {
                dial_911(g, &self.state, CallTarget::MapWaypoint)?;
            }
            ROW_DISMISS => {
                cleanup_dispatch(g, &self.state, true);
            }
            ROW_FALSE_REPORT => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.false_report_penalty = !st.config.false_report_penalty;
                    st.config
                };
                save_config(g, cfg);
            }
            ROW_UNITS => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.toggle_units();
                    st.config
                };
                save_config(g, cfg);
            }
            ROW_COOLDOWN => {
                let cfg = {
                    let mut st = self.state.borrow_mut();
                    st.config.cycle_cooldown();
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
// Host Unit Tests (`cargo test --lib --target aarch64-apple-darwin`)
// -------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_idle_enroute_investigating_engaging_then_cleared() {
        let mut dm = DispatchMachine::default();
        let cfg = Call911Config::default();
        let scene = Vec3::new(100.0, 200.0, 10.0);

        assert_eq!(dm.phase, DispatchPhase::Idle);
        assert!(dm.can_dial(1_000, cfg).is_ok());

        // Place call — never triggers wanted or immediate arrival.
        dm.start_call(1_000, CallTarget::PlayerLocation, scene, 110.0);
        assert!(matches!(dm.phase, DispatchPhase::EnRoute { .. }));

        // Still approaching (60m away).
        let a1 = dm.step(5_000, true, 60.0, false, 5.0, 0, cfg);
        assert_eq!(a1, DispatchAction::None);
        assert_eq!(dm.status_label(), "Dispatch: En Route (60m)");

        // Arrives within 25m -> Investigating.
        let a2 = dm.step(10_000, true, 22.0, false, 5.0, 0, cfg);
        assert_eq!(a2, DispatchAction::ArriveAndInvestigate);
        assert!(matches!(dm.phase, DispatchPhase::Investigating { .. }));

        // Threat spotted during investigation -> EngagingCriminal!
        let a3 = dm.step(13_000, true, 12.0, true, 5.0, 0, cfg);
        assert_eq!(a3, DispatchAction::EngageThreat { first_contact: true });
        assert!(matches!(dm.phase, DispatchPhase::EngagingCriminal { .. }));

        // Threat still active -> keeps engaging.
        let a4 = dm.step(16_000, true, 10.0, true, 5.0, 0, cfg);
        assert_eq!(a4, DispatchAction::EngageThreat { first_contact: false });

        // Threat neutralized -> waits grace window, then clears scene.
        let a5 = dm.step(20_000, true, 10.0, false, 5.0, 0, cfg);
        assert_eq!(a5, DispatchAction::None);
        let a6 = dm.step(22_500, true, 10.0, false, 5.0, 0, cfg);
        assert_eq!(a6, DispatchAction::ClearScene(ClearReason::ThreatNeutralized));
        assert!(matches!(dm.phase, DispatchPhase::Cleared { .. }));

        // Despawn grace expires -> CleanupUnits & Idle.
        let a7 = dm.step(43_000, true, 10.0, false, 5.0, 0, cfg);
        assert_eq!(a7, DispatchAction::CleanupUnits);
        assert_eq!(dm.phase, DispatchPhase::Idle);
    }

    #[test]
    fn false_report_triggers_one_star_when_caller_stays_with_no_threat() {
        let mut dm = DispatchMachine::default();
        let cfg = Call911Config::default(); // false_report_penalty = true
        let scene = Vec3::new(0.0, 0.0, 0.0);

        dm.start_call(1_000, CallTarget::PlayerLocation, scene, 100.0);
        assert_eq!(
            dm.step(6_000, true, 20.0, false, 8.0, 0, cfg),
            DispatchAction::ArriveAndInvestigate
        );

        // Before 9s investigation window finishes -> still investigating.
        assert_eq!(
            dm.step(14_000, true, 10.0, false, 8.0, 0, cfg),
            DispatchAction::None
        );

        // After 9s investigation window with caller < 30m and 0 wanted -> FalseReport!
        assert_eq!(
            dm.step(15_500, true, 10.0, false, 12.0, 0, cfg),
            DispatchAction::TriggerFalseReport
        );
        assert!(matches!(dm.phase, DispatchPhase::FalseReport { .. }));
    }

    #[test]
    fn false_report_toggle_off_clears_without_wanted_level() {
        let mut dm = DispatchMachine::default();
        let cfg = Call911Config {
            false_report_penalty: false,
            ..Call911Config::default()
        };
        let scene = Vec3::new(0.0, 0.0, 0.0);

        dm.start_call(1_000, CallTarget::PlayerLocation, scene, 100.0);
        assert_eq!(
            dm.step(6_000, true, 18.0, false, 5.0, 0, cfg),
            DispatchAction::ArriveAndInvestigate
        );

        // Caller stayed right at the scene, but False Report Penalty is OFF -> Cleared, no star!
        assert_eq!(
            dm.step(16_000, true, 10.0, false, 5.0, 0, cfg),
            DispatchAction::ClearScene(ClearReason::NothingFound)
        );
        assert!(matches!(dm.phase, DispatchPhase::Cleared { .. }));
    }

    #[test]
    fn distraction_call_or_caller_left_clears_without_wanted_level() {
        let mut dm = DispatchMachine::default();
        let cfg = Call911Config::default(); // false_report_penalty = true
        let waypoint_scene = Vec3::new(500.0, 500.0, 10.0);

        dm.start_call(2_000, CallTarget::MapWaypoint, waypoint_scene, 120.0);
        assert_eq!(
            dm.step(10_000, true, 24.0, false, 180.0, 0, cfg),
            DispatchAction::ArriveAndInvestigate
        );

        // Investigation finishes with caller 180m away (> 35m) -> Cleared (CallerLeft), NO wanted!
        assert_eq!(
            dm.step(19_500, true, 15.0, false, 180.0, 0, cfg),
            DispatchAction::ClearScene(ClearReason::CallerLeft)
        );
        assert!(matches!(
            dm.phase,
            DispatchPhase::Cleared {
                reason: ClearReason::CallerLeft,
                ..
            }
        ));
    }

    #[test]
    fn cooldown_gating_respects_presets() {
        let mut dm = DispatchMachine::default();
        let mut cfg = Call911Config::default(); // 15s default
        let scene = Vec3::ZERO;

        assert!(dm.can_dial(10_000, cfg).is_ok());
        dm.start_call(10_000, CallTarget::PlayerLocation, scene, 95.0);

        assert_eq!(dm.can_dial(15_000, cfg), Err(10_000));
        assert_eq!(dm.can_dial(24_999, cfg), Err(1));
        assert!(dm.can_dial(25_000, cfg).is_ok());

        // Cycle to 30s preset.
        cfg.cycle_cooldown();
        assert_eq!(cfg.cooldown_label(), "30s");
        assert_eq!(dm.can_dial(25_000, cfg), Err(15_000));
        assert!(dm.can_dial(40_000, cfg).is_ok());

        // Cycle to 60s preset.
        cfg.cycle_cooldown();
        assert_eq!(cfg.cooldown_label(), "60s");
        assert_eq!(dm.can_dial(40_000, cfg), Err(30_000));
        assert!(dm.can_dial(70_000, cfg).is_ok());
    }

    #[test]
    fn criminal_threat_classification_excludes_cops_and_player() {
        let base = ThreatSignals {
            is_player: false,
            is_dispatched_officer: false,
            is_alive: true,
            is_human: true,
            is_leo_model: false,
            friendly_to_cops: false,
            in_combat_task: false,
            hates_player: false,
            fired_recently: false,
            is_armed: false,
        };

        // Unarmed peaceful civilian is NOT a threat.
        assert!(!is_criminal_threat(base));

        // Armed non-cop is a threat.
        assert!(is_criminal_threat(ThreatSignals {
            is_armed: true,
            ..base
        }));

        // Combat / hostile / recent shooter is a threat.
        assert!(is_criminal_threat(ThreatSignals {
            in_combat_task: true,
            ..base
        }));
        assert!(is_criminal_threat(ThreatSignals {
            hates_player: true,
            ..base
        }));
        assert!(is_criminal_threat(ThreatSignals {
            fired_recently: true,
            ..base
        }));

        // Armed player or armed cop is NEVER flagged as a criminal threat.
        assert!(!is_criminal_threat(ThreatSignals {
            is_player: true,
            is_armed: true,
            in_combat_task: true,
            ..base
        }));
        assert!(!is_criminal_threat(ThreatSignals {
            is_dispatched_officer: true,
            is_armed: true,
            in_combat_task: true,
            ..base
        }));
        assert!(!is_criminal_threat(ThreatSignals {
            is_leo_model: true,
            is_armed: true,
            ..base
        }));
        assert!(!is_criminal_threat(ThreatSignals {
            friendly_to_cops: true,
            is_armed: true,
            ..base
        }));
    }

    #[test]
    fn cruiser_classification_accepts_police_cars_and_rejects_boats_and_civilians() {
        assert!(classify_police_cruiser("VCPD Police Cruiser"));
        assert!(classify_police_cruiser("Police Interceptor"));
        assert!(classify_police_cruiser("Unmarked Cruiser"));
        assert!(classify_police_cruiser("Sheriff SUV"));
        assert!(!classify_police_cruiser("Police Predator Boat"));
        assert!(!classify_police_cruiser("Police Maverick Helicopter"));
        assert!(!classify_police_cruiser("Gauntlet Hellfire"));
        assert!(!classify_police_cruiser("Banshee"));
    }

    #[test]
    fn toml_keybind_seeding_adds_alt_9_and_preserves_user_rebinds() {
        // Fresh TOML with only menu key -> seeds call_911 = "Alt+9".
        let seeded = seed_missing_keybindings_toml("[keys]\nmenu = \"F7\"\n")
            .expect("expected missing call_911 key to be seeded");
        let (cfg, _) = Config::parse(&seeded);
        assert_eq!(cfg.get("keys.menu"), Some("F7"));
        assert_eq!(cfg.get("keys.call_911"), Some("Alt+9"));

        // Running again on already-seeded TOML is a no-op.
        assert!(seed_missing_keybindings_toml(&seeded).is_none());

        // Custom user rebind is never overwritten.
        let custom = "[keys]\nmenu = \"F7\"\ncall_911 = \"Ctrl+9\"\n";
        assert!(seed_missing_keybindings_toml(custom).is_none());
    }
}
