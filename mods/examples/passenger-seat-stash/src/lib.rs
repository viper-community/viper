//! Passenger Seat Stash (`viper_passenger_seat_stash` v0.2.3): a trunk for vehicles that have none.
//! - **Cars (front passenger seat, works like a trunk)**: change into saved outfits `#1..#3`, stash the
//!   weapon in hand, or **Store All Big Guns** (rifles, shotguns, snipers, machine guns, launchers:
//!   the long guns that take a weapon-wheel slot and can't be concealed), and take any one back.
//!   Blocks your partner from the seat while weapons are on it, until **Clean Up Car**.
//! - **Motorcycles**: no storage box (the game doesn't say which bikes have one); up to 2 large
//!   firearms strapped visibly on the left/right sides.
//! - **Bicycles**: 1 large firearm strapped visibly on the frame.
//! - **Saved Outfits**: saved and cleared only from the menu away from vehicles (like a wardrobe);
//!   at a car you can only change into them, as with a real trunk.
//! - **Police Armed-Sighting Awareness** (`Police Spot Strapped Guns: On / Off`, default `On`):
//!   alert police within line of sight (`<= 22m`) spot long-arms strapped to motorcycles/bicycles.
//!
//! ## Default Hotkeys (rebindable in VIper Launcher → Key Bindings or `mods/viper_passenger_seat_stash.toml`)
//! - **Mod Menu**: auto-assigned free `F5`–`F12` key by VIper Launcher (`m.mod_menu(...)`)
//! - **`seat_stash_quick`** (`Alt+S`): opens the same menu (never stashes or cleans up by itself)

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
use viper::commands::Args;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{
    Chord, Error, Flow, Gait, Game, Key, Mod, Model, Object, Ped, Player, Result, ScriptHandle,
    Seat, TaskId, TaskKind, Vehicle, Weapon,
};
use viper_rt::command as raw_cmd;
use viper_rt::config::Config;
use viper_rt::engine::{self, rd};
use viper_rt::layout::game as cmd;
use viper_rt::link::game_addr;
use viper_rt::math::Vec3;
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

// ---------------------------------------------------------------------------
// Constants & Verified GTA VI Engine Offsets
// ---------------------------------------------------------------------------

const MOD_VERSION: &str = "0.2.3";

const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);
const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;
const NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS: u64 = 0xF150_8EDE_145A_52C5;
const REL_DISLIKE: u32 = 4;
const REL_HATE: u32 = 5;

// Verified GTA VI 1.0.2.1 entity attachment & collision natives (resolved dynamically at runtime).
const HASH_ATTACH_ENTITY_TO_ENTITY: u64 = 0x54F8_6920_9464_42C7;
const HASH_DETACH_ENTITY: u64 = 0x4071_352C_9B32_1629;
const HASH_SET_ENTITY_COLLISION: u64 = 0xF6BA_C473_0990_7DF6;

// Verified EquipComponent lookup (`EquipComponent* (u32 entityId)`) in game_scarlett_master.exe 1.0.2.1.
const EQUIP_COMPONENT_RVA: u32 = 0x050E_1520;
const EQUIP_COMPONENT_SIG: [u8; 16] = [
    0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D,
    0x00, 0x00, 0x06, 0x00, 0x75, 0x3A, 0x81, 0xE1,
];
const C25_CURRENT_RIGHT: usize = 0x88;

/// Default keyboard shortcut for the quick stash / clean-up toggle (`Alt+S`).
const DEFAULT_KEY_SEAT_STASH_QUICK: &str = "Alt+S";

/// Saved outfit slots (`#1..#3`), all of which a car's passenger seat carries.
const MAX_SAVED_OUTFITS: usize = 3;
/// A car's passenger seat holds a whole arsenal, like a trunk.
const MAX_STASHED_WEAPONS: usize = 64;
/// Strap slots: motorcycles use both (left = 0, right = 1), bicycles only the frame (0).
const MAX_STRAPS: usize = 2;
const MAX_MOTO_STRAPPED_WEAPONS: usize = 2;
const MAX_BICYCLE_STRAPPED_WEAPONS: usize = 1;

const INTERACT_RADIUS_M: f32 = 4.5;
const CLEANUP_SEARCH_RADIUS_M: f32 = 12.0;
const PARTNER_BOARD_CHECK_RADIUS_M: f32 = 8.0;
const PARTNER_INVITE_RADIUS_M: f32 = 20.0;
const PARTNER_FALLBACK_RADIUS_M: f32 = 60.0;
const STORY_PARTNER_MAX_RADIUS_M: f32 = 120.0;
const POLICE_SIGHTING_RADIUS_M: f32 = 22.0;
const BIKE_PROXIMITY_FOR_POLICE_M: f32 = 4.5;

// Monitor tick intervals & cooldowns.
const WATCH_INTERVAL_MS: u64 = 250;
const MENU_REFRESH_MS: u64 = 350;
const BLOCK_TOAST_COOLDOWN_MS: u64 = 5_000;
const POLICE_SIGHTING_COOLDOWN_MS: u64 = 15_000;
const OUTFIT_FREE_DELAY_MS: u64 = 2_000;
/// How long after a removal request the mod checks the weapon really left the inventory (the game
/// applies removals a moment later); a weapon still carried is taken back out of the stash.
const REMOVAL_CHECK_MS: u64 = 1_500;

// Persistent mod settings keys.
const KEY_VEHICLE_MODE: &str = "passenger_seat_stash.vehicle_mode";
const KEY_BLOCK_PARTNER: &str = "passenger_seat_stash.block_partner";
const KEY_POLICE_SPOT_STRAPPED: &str = "passenger_seat_stash.police_spot_strapped";
const KEY_SAVED_OUTFIT_PREFIX: &str = "passenger_seat_stash.saved_outfit.";
const KEY_SAVED_MODEL_PREFIX: &str = "passenger_seat_stash.saved_model.";
const KEY_SAVED_NAME_PREFIX: &str = "passenger_seat_stash.saved_name.";

// Toasts.
const TOAST_SEAT_OCCUPIED: &str = "Passenger seat is occupied — cannot stash!";
const TOAST_PARTNER_BLOCKED: &str =
    "Partner can't sit here — passenger seat is full of gear! Clean up first.";
const TOAST_MOTO_STRAPS_FULL: &str =
    "Both motorcycle sides already carry a strapped firearm (2/2)!";
const TOAST_BICYCLE_STRAPPED_FULL: &str = "Bicycle can only carry 1 strapped large firearm!";
const TOAST_POLICE_SPOTTED_GUN: &str = "Police spotted the rifle strapped to your bike!";
const TOAST_WARDROBE_AWAY: &str =
    "Saved outfits are managed away from vehicles — at a car you can only change into them.";

// Menu page IDs.
const PAGE_MAIN: u32 = 0;
const PAGE_OUTFITS: u32 = 1;
const PAGE_WEAPONS: u32 = 2;
const PAGE_STRAPS: u32 = 3;
const PAGE_WARDROBE: u32 = 6;

// Read-only piece -> kind table from GTA VI's wardrobe catalog (verified in outfit-lock).
const PIECES_GLOBAL: u32 = 0x0AB5_66C0;
const PIECES_SITE: u32 = 0x041A_8CA2;
const PIECES_SITE_BYTES: [u8; 7] = [0x48, 0x8b, 0x0d, 0x67, 0x60, 0x85, 0x05];
const PIECE_SIZE: usize = 0x58;
const PIECE_PARENT: usize = 0x04;
const PIECE_KIND: usize = 0x18;


// Verified GTA VI 1.0.2.1 LEO / police / security ped model hashes (from enemy-marker).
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
];

/// Unique identity for a live vehicle in `Pool::Vehicles`: `(address, pool_slot_and_gen)`.
type VehicleKey = (usize, u32);
/// Unique identity for a live prop object in `Pool::Objects`: `(address, pool_slot_and_gen)`.
type ObjectKey = (usize, u32);

// ---------------------------------------------------------------------------
// Abstract Store Trait (enables pure-Rust host unit tests)
// ---------------------------------------------------------------------------

trait StateStore {
    fn get_str(&self, key: &str) -> Option<String>;
    fn get_bool(&self, key: &str) -> Option<bool>;
    fn get_i64(&self, key: &str) -> Option<i64>;
    fn set_str(&mut self, key: &str, value: &str);
    fn set_bool(&mut self, key: &str, value: bool);
    fn set_i64(&mut self, key: &str, value: i64);
    fn remove_key(&mut self, key: &str);
}

impl StateStore for viper::Store<'_> {
    fn get_str(&self, key: &str) -> Option<String> {
        self.get(key)
    }
    fn get_bool(&self, key: &str) -> Option<bool> {
        viper::Store::get_bool(self, key)
    }
    fn get_i64(&self, key: &str) -> Option<i64> {
        viper::Store::get_i64(self, key)
    }
    fn set_str(&mut self, key: &str, value: &str) {
        let _ = self.set(key, value);
    }
    fn set_bool(&mut self, key: &str, value: bool) {
        let _ = self.set(key, value);
    }
    fn set_i64(&mut self, key: &str, value: i64) {
        let _ = self.set(key, value);
    }
    fn remove_key(&mut self, key: &str) {
        let _ = self.remove(key);
    }
}

// ---------------------------------------------------------------------------
// Core Pure-Rust Domain Types & Logic
// ---------------------------------------------------------------------------

/// Controls which 4-wheeled cars/trucks can use the passenger seat as a stash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VehicleMode {
    /// Default: 2-seaters (supercars, sports cars, roadsters) & vehicles with no separate trunk.
    NoTrunkOrTwoSeater,
    /// Any vehicle that has a front passenger seat (`passenger_seats >= 1`).
    AllWithPassengerSeat,
}

impl VehicleMode {
    fn from_i64(v: i64) -> Self {
        match v {
            1 => Self::AllWithPassengerSeat,
            _ => Self::NoTrunkOrTwoSeater,
        }
    }

    fn as_i64(self) -> i64 {
        match self {
            Self::NoTrunkOrTwoSeater => 0,
            Self::AllWithPassengerSeat => 1,
        }
    }

    fn toggle(self) -> Self {
        match self {
            Self::NoTrunkOrTwoSeater => Self::AllWithPassengerSeat,
            Self::AllWithPassengerSeat => Self::NoTrunkOrTwoSeater,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::NoTrunkOrTwoSeater => "No-Trunk / 2-Seaters",
            Self::AllWithPassengerSeat => "All Vehicles",
        }
    }
}

/// High-level vehicle storage category determining stash layout and limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VehicleCategory {
    /// Car / supercar / 2-seater / truck: passenger-seat stash (saved outfits #1-#3, weapons).
    Car,
    /// Motorcycle / scooter / chopper: 2 visibly strapped large firearms (no storage box).
    Motorcycle,
    /// Bicycle: 1 visibly strapped large firearm on the frame.
    Bicycle,
}

impl VehicleCategory {
    /// Saved outfits a vehicle lets you change into (only a car's passenger seat).
    fn max_outfits(self) -> usize {
        match self {
            Self::Car => MAX_SAVED_OUTFITS,
            Self::Motorcycle | Self::Bicycle => 0,
        }
    }

    fn max_strapped_weapons(self) -> usize {
        match self {
            Self::Car => 0,
            Self::Motorcycle => MAX_MOTO_STRAPPED_WEAPONS,
            Self::Bicycle => MAX_BICYCLE_STRAPPED_WEAPONS,
        }
    }

    fn short_label(self) -> &'static str {
        match self {
            Self::Car => "Car Passenger Seat",
            Self::Motorcycle => "Motorcycle Side Straps",
            Self::Bicycle => "Bicycle Frame Strap",
        }
    }
}

/// Weapon classification, from the game's own weapon data where it can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeaponSize {
    /// Concealable: pistols, revolvers, stun gun, melee, thrown, and anything sharing the pistols'
    /// carry slots.
    Small,
    /// Long guns you can't conceal (rifles, shotguns, snipers, machine guns, launchers, and SMGs
    /// unless the game files them with the pistols): what "Store All Big Guns" takes and what
    /// straps onto motorcycles (max 2) and bicycles (max 1).
    Large,
    /// Items in the weapon wheel that take no weapon slot (binoculars, fishing rod, phone, camera):
    /// never stashed.
    Tool,
}

fn has_word(haystack_lower: &str, word: &str) -> bool {
    haystack_lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == word)
}

fn any_substr(haystack_lower: &str, needles: &[&str]) -> bool {
    needles.iter().any(|s| haystack_lower.contains(s))
}

fn any_word(haystack_lower: &str, words: &[&str]) -> bool {
    words.iter().any(|w| has_word(haystack_lower, w))
}

/// Classifies a vehicle into `Bicycle`, `Motorcycle`, or `Car` using its catalog label and
/// structural properties (`wheel_count`, `passenger_seats`, `door_count`).
fn classify_vehicle_category(
    label: &str,
    wheel_count: u32,
    passenger_seats: u32,
    door_count: u32,
) -> VehicleCategory {
    let n = label.to_ascii_lowercase();

    // 1. Bicycles (never match police/patrol cruisers!).
    let is_police_or_boat = any_substr(
        &n,
        &[
            "police", "patrol", "sheriff", "vcpd", "lspd", "unmarked", "interceptor", "boat",
            "yacht", "jet ski", "seashark", "heli", "plane", "aircraft",
        ],
    );
    if !is_police_or_boat {
        let bicycle_name = any_substr(
            &n,
            &[
                "bicycle",
                "tri-cycles",
                "tribike",
                "whippet",
                "endurex",
                "fixter",
                "inductor",
                "scorcher",
                "beach cruiser",
                "pedal bike",
            ],
        ) || any_word(&n, &["bmx", "bicycle", "tribike"])
            || (any_word(&n, &["cruiser"]) && wheel_count <= 2 && door_count == 0 && passenger_seats == 0);
        if bicycle_name {
            return VehicleCategory::Bicycle;
        }
    }

    // 2. Motorcycles (known makes/models OR 2-wheeled doorless motor vehicle).
    let non_moto = any_substr(
        &n,
        &[
            "boat", "yacht", "heli", "helicopter", "plane", "aircraft", "jet", "blimp", "trailer",
            "train", "tram", "sub", "seashark", "dinghy", "forklift", "tractor",
        ],
    );
    if !non_moto {
        let moto_name = any_substr(
            &n,
            &[
                "motorcycle",
                "motorbike",
                "chopper",
                "bati",
                "sanchez",
                "faggio",
                "hakuchou",
                "akuma",
                "pcj",
                "nrg",
                "daemon",
                "hexer",
                "bagger",
                "sovereign",
                "wolfsbane",
                "zombie",
                "nightblade",
                "avarus",
                "sanctus",
                "chimera",
                "gargoyle",
                "cliffhanger",
                "bf400",
                "enduro",
                "esskey",
                "diabolus",
                "vortex",
                "defiler",
                "manchez",
                "carbon rs",
                "double-t",
                "double t",
                "ruffian",
                "vader",
                "nemesis",
                "thrust",
                "vindicator",
                "lectro",
                "innovation",
                "shinobi",
                "reever",
                "powersurge",
                "shotaro",
                "oppressor",
                "western",
                "shitzu",
                "nagasaki",
                "principe",
                "dirtbike",
                "dirt bike",
                "scooter",
                "moped",
                "sportbike",
                "superbike",
                "cafe racer",
                "bobber",
                "streetfighter",
            ],
        ) || any_word(&n, &["bike", "lcc", "fcr", "moto", "trike"]);
        if moto_name || (wheel_count == 2 && door_count == 0) {
            return VehicleCategory::Motorcycle;
        }
    }

    VehicleCategory::Car
}

/// Group/name fallback of [`classify_weapon`]: `WeaponSize::Small` (concealable sidearm) or
/// `WeaponSize::Large` (long gun that can't be concealed).
fn classify_weapon_size(group: &str, name: &str) -> WeaponSize {
    let g = group.trim().to_ascii_lowercase();
    match g.as_str() {
        "rifle" | "shotgun" | "smg" | "sniper" | "machine gun" | "heavy" => {
            return WeaponSize::Large;
        }
        "pistol" | "revolver" | "stun gun" | "melee" | "thrown" => {
            return WeaponSize::Small;
        }
        _ => {}
    }

    // Fallback by weapon display name when catalog group is empty/custom.
    let n = name.to_ascii_lowercase();
    if any_substr(
        &n,
        &[
            "rifle",
            "carbine",
            "shotgun",
            "smg",
            "submachine",
            "sniper",
            "marksman",
            "machine gun",
            "lmg",
            "minigun",
            "launcher",
            "rpg",
            "railgun",
            "musket",
            "ak-47",
            "ak47",
            "m4",
            "ar-15",
            "ar15",
            "sweeper",
            "gusenberg",
            "pdw",
        ],
    ) {
        WeaponSize::Large
    } else {
        WeaponSize::Small
    }
}

/// Classifies a weapon with the game's carry kind when it is known, then its group and name.
///
/// The game limits how many weapons of carry kind 1, 2 and 3 the player may carry (one per wheel
/// slot); every other kind takes no slot at all (binoculars, fishing rod, phone): those are
/// [`WeaponSize::Tool`]. `handgun_kind` is the carry kind the game gives pistols: a weapon of the
/// same kind shares the holster slots and counts as concealable. Without a readable carry kind the
/// weapon group and name decide, as in 0.2.2.
fn classify_weapon(
    group: &str,
    name: &str,
    carry_kind: Option<u32>,
    handgun_kind: Option<u32>,
) -> WeaponSize {
    if let Some(kind) = carry_kind {
        if !(1..=3).contains(&kind) {
            return WeaponSize::Tool;
        }
        if handgun_kind == Some(kind) {
            return WeaponSize::Small;
        }
    }
    classify_weapon_size(group, name)
}

/// The carry kind most pistols have (`None` if no pistol's kind could be read).
fn handgun_kind_from<'a>(entries: impl Iterator<Item = (&'a str, Option<u32>)>) -> Option<u32> {
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    for (group, kind) in entries {
        if group.eq_ignore_ascii_case("pistol") {
            if let Some(k) = kind.filter(|k| (1..=3).contains(k)) {
                *counts.entry(k).or_insert(0) += 1;
            }
        }
    }
    counts.into_iter().max_by_key(|&(_, n)| n).map(|(k, _)| k)
}

/// Result of checking whether a car is eligible for passenger-seat stashing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VehicleEligibility {
    Eligible,
    /// Vehicle has no front passenger seat (e.g. 1-seat forklift, jet ski).
    NoPassengerSeat,
    /// Vehicle has a rear bench & trunk while in `NoTrunkOrTwoSeater` mode.
    HasTrunkOrMultiSeat,
}

/// Pure car eligibility rule:
/// - Must have at least 1 passenger seat (`seat 0`).
/// - In `NoTrunkOrTwoSeater` mode, eligible if it is a 2-seater (`passenger_seats == 1`, covering
///   supercars, sports coupes, roadsters, and single-cab trucks) OR has `door_count <= 3` (no
///   separate trunk/boot lid).
/// - In `AllWithPassengerSeat` mode, any vehicle with `passenger_seats >= 1` is eligible.
fn evaluate_vehicle_eligibility(
    mode: VehicleMode,
    passenger_seats: u32,
    door_count: u32,
) -> VehicleEligibility {
    if passenger_seats == 0 {
        return VehicleEligibility::NoPassengerSeat;
    }
    match mode {
        VehicleMode::AllWithPassengerSeat => VehicleEligibility::Eligible,
        VehicleMode::NoTrunkOrTwoSeater => {
            if passenger_seats == 1 || door_count <= 3 {
                VehicleEligibility::Eligible
            } else {
                VehicleEligibility::HasTrunkOrMultiSeat
            }
        }
    }
}

/// A saved outfit (wardrobe slot) the passenger seat lets you change into.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StashedOutfit {
    name: String,
    model: Model,
    items: Vec<Item>,
}

/// A stashed weapon + saved ammo stored on a car seat or a motorcycle/bicycle strap.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StashedWeapon {
    hash: u32,
    ammo: u32,
    name: String,
    size: WeaponSize,
    prop_model_hash: Option<u64>,
    prop_obj: Option<ObjectKey>,
}

/// Where a weapon was stashed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeaponPlacement {
    CarSeat(usize),
    Strapped(usize),
}

/// Everything stored on one vehicle: a car's passenger seat, or a bike's straps.
#[derive(Clone, Debug)]
struct VehicleStash {
    category: VehicleCategory,
    /// Car passenger seat (up to [`MAX_STASHED_WEAPONS`]). Always empty on two-wheelers.
    weapons: Vec<StashedWeapon>,
    /// Visibly strapped large firearms: motorcycle `[0]` left / `[1]` right, bicycle `[0]` frame.
    straps: [Option<StashedWeapon>; MAX_STRAPS],
}

/// Errors returned by pure stash operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StashError {
    SeatOccupied,
    WeaponSlotsFull,
    StrappedSlotsFull,
    /// A concealable weapon on a two-wheeler: there is no storage box, only straps for long guns.
    SmallWeaponCannotStrap,
    /// An item that takes no weapon slot (binoculars, fishing rod, ...).
    NotAWeapon,
    SlotEmpty,
    AlreadyClean,
}

/// Summary returned by `clean_up`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CleanupResult {
    returned_weapons: Vec<StashedWeapon>,
    removed_props: Vec<ObjectKey>,
}

impl VehicleStash {
    fn new(category: VehicleCategory) -> Self {
        Self {
            category,
            weapons: Vec::new(),
            straps: [None, None],
        }
    }

    /// True whenever at least 1 seat weapon or strapped firearm is stored.
    fn is_active(&self) -> bool {
        !self.weapons.is_empty() || self.straps.iter().any(Option::is_some)
    }

    /// Number of visibly strapped large firearms (exposed to police line-of-sight).
    fn visible_strapped_count(&self) -> usize {
        self.straps.iter().filter(|s| s.is_some()).count()
    }

    fn first_free_strap(&self) -> Option<usize> {
        let max = self.category.max_strapped_weapons().min(MAX_STRAPS);
        (0..max).find(|&i| self.straps[i].is_none())
    }

    fn has_any_live_props(&self) -> bool {
        self.weapons.iter().any(|w| w.prop_obj.is_some())
            || self.straps.iter().flatten().any(|w| w.prop_obj.is_some())
    }

    /// Takes every prop key out of the stash (for deleting them in the world).
    fn take_props(&mut self) -> Vec<ObjectKey> {
        let mut props = Vec::new();
        for w in self.weapons.iter_mut().chain(self.straps.iter_mut().flatten()) {
            if let Some(p) = w.prop_obj.take() {
                props.push(p);
            }
        }
        props
    }

    /// Context-aware weapon stashing:
    /// - Car: front passenger seat (any slotted weapon, requires an unoccupied seat).
    /// - Motorcycle / bicycle: `Large` -> first free strap; anything else is refused (no box).
    fn stash_weapon_auto(
        &mut self,
        seat_occupied_by_ped: bool,
        weapon: StashedWeapon,
    ) -> core::result::Result<WeaponPlacement, StashError> {
        if weapon.size == WeaponSize::Tool {
            return Err(StashError::NotAWeapon);
        }
        match self.category {
            VehicleCategory::Car => {
                if seat_occupied_by_ped {
                    return Err(StashError::SeatOccupied);
                }
                if self.weapons.len() >= MAX_STASHED_WEAPONS {
                    return Err(StashError::WeaponSlotsFull);
                }
                self.weapons.push(weapon);
                Ok(WeaponPlacement::CarSeat(self.weapons.len() - 1))
            }
            VehicleCategory::Motorcycle | VehicleCategory::Bicycle => {
                if weapon.size != WeaponSize::Large {
                    return Err(StashError::SmallWeaponCannotStrap);
                }
                let Some(idx) = self.first_free_strap() else {
                    return Err(StashError::StrappedSlotsFull);
                };
                self.straps[idx] = Some(weapon);
                Ok(WeaponPlacement::Strapped(idx))
            }
        }
    }

    fn retrieve_weapon(&mut self, slot_idx: usize) -> core::result::Result<StashedWeapon, StashError> {
        if slot_idx >= self.weapons.len() {
            return Err(StashError::SlotEmpty);
        }
        Ok(self.weapons.remove(slot_idx))
    }

    fn retrieve_strapped_weapon(
        &mut self,
        slot_idx: usize,
    ) -> core::result::Result<StashedWeapon, StashError> {
        self.straps
            .get_mut(slot_idx)
            .and_then(Option::take)
            .ok_or(StashError::SlotEmpty)
    }

    /// Takes the most recently stashed copy of weapon `hash` back out (seat first, then straps):
    /// used when the game kept the weapon in the player's inventory after all.
    fn take_back(&mut self, hash: u32) -> Option<StashedWeapon> {
        if let Some(i) = self.weapons.iter().rposition(|w| w.hash == hash) {
            return Some(self.weapons.remove(i));
        }
        self.straps
            .iter_mut()
            .rev()
            .find(|s| s.as_ref().is_some_and(|w| w.hash == hash))
            .and_then(Option::take)
    }

    fn clean_up(&mut self) -> core::result::Result<CleanupResult, StashError> {
        if !self.is_active() {
            return Err(StashError::AlreadyClean);
        }
        let removed_props = self.take_props();
        let mut returned_weapons = core::mem::take(&mut self.weapons);
        returned_weapons.extend(self.straps.iter_mut().filter_map(Option::take));
        Ok(CleanupResult {
            returned_weapons,
            removed_props,
        })
    }

    fn seat_status_text(&self, seat_occupied_by_ped: bool) -> String {
        match self.category {
            VehicleCategory::Car => {
                if seat_occupied_by_ped {
                    String::from("Occupied (Ped)")
                } else if self.is_active() {
                    let w = self.weapons.len();
                    format!("Stash Active ({w} {})", if w == 1 { "gun" } else { "guns" })
                } else {
                    String::from("Empty")
                }
            }
            VehicleCategory::Motorcycle => {
                let s = self.visible_strapped_count();
                format!("Straps {s}/{MAX_MOTO_STRAPPED_WEAPONS} (Visible)")
            }
            VehicleCategory::Bicycle => {
                let s = self.visible_strapped_count();
                if s > 0 {
                    format!("Strapped {s}/{MAX_BICYCLE_STRAPPED_WEAPONS} Large (Visible)")
                } else {
                    format!("Frame Strap Empty (0/{MAX_BICYCLE_STRAPPED_WEAPONS})")
                }
            }
        }
    }
}

fn strap_name(category: VehicleCategory, slot_idx: usize) -> &'static str {
    match (category, slot_idx) {
        (VehicleCategory::Bicycle, _) => "bicycle frame strap",
        (_, 0) => "motorcycle left side",
        _ => "motorcycle right side",
    }
}

/// Pure decision for the partner seat-blocking monitor (cars only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartnerBlockAction {
    None,
    /// Ped is already sitting in `Seat::Passenger(0)`: gently step them back out.
    EjectPassenger { notify: bool },
    /// Partner is running `TaskKind::ENTER_VEHICLE` near the stashed car: cancel boarding.
    CancelBoarding { notify: bool },
}

/// Evaluates whether the partner (or another non-player ped) should be blocked from `Seat::Passenger(0)`.
#[allow(clippy::too_many_arguments)]
fn evaluate_partner_block(
    block_enabled: bool,
    stash_active: bool,
    passenger_is_non_player_ped: bool,
    partner_entering_vehicle: bool,
    partner_within_board_radius: bool,
    seat_is_free: bool,
    now_ms: u64,
    last_toast_ms: Option<u64>,
) -> PartnerBlockAction {
    if !block_enabled || !stash_active {
        return PartnerBlockAction::None;
    }
    let can_notify = last_toast_ms
        .map(|prev| now_ms.saturating_sub(prev) >= BLOCK_TOAST_COOLDOWN_MS)
        .unwrap_or(true);
    if passenger_is_non_player_ped {
        return PartnerBlockAction::EjectPassenger { notify: can_notify };
    }
    if partner_entering_vehicle && partner_within_board_radius && seat_is_free {
        return PartnerBlockAction::CancelBoarding { notify: can_notify };
    }
    PartnerBlockAction::None
}

/// Pure decision for police spotting visibly strapped large firearms on motorcycles/bicycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PoliceSightingAction {
    None,
    /// Officer spotted >= 1 visibly strapped large firearm on the player's bike.
    SpotAndEscalate { new_wanted_level: u32 },
}

/// Evaluates whether a nearby officer spots visibly strapped large firearms on the player's
/// motorcycle or bicycle.
///
/// Weapons on a car's passenger seat do NOT contribute to `strapped_large_count` and will NEVER
/// trigger a sighting.
#[allow(clippy::too_many_arguments)]
fn evaluate_police_sighting(
    feature_enabled: bool,
    strapped_large_count: usize,
    player_riding_or_near_bike: bool,
    player_ignored_by_police: bool,
    current_wanted_level: u32,
    leo_in_los_within_range: bool,
    leo_is_alert_or_searching: bool,
    now_ms: u64,
    last_sighting_ms: Option<u64>,
) -> PoliceSightingAction {
    if !feature_enabled
        || strapped_large_count == 0
        || !player_riding_or_near_bike
        || player_ignored_by_police
        || !leo_in_los_within_range
    {
        return PoliceSightingAction::None;
    }
    let police_looking = current_wanted_level > 0 || leo_is_alert_or_searching;
    if !police_looking {
        return PoliceSightingAction::None;
    }
    let off_cooldown = last_sighting_ms
        .map(|prev| now_ms.saturating_sub(prev) >= POLICE_SIGHTING_COOLDOWN_MS)
        .unwrap_or(true);
    if !off_cooldown {
        return PoliceSightingAction::None;
    }
    let new_wanted_level = match current_wanted_level {
        0 => 1,
        1 => 2,
        w => w,
    };
    PoliceSightingAction::SpotAndEscalate { new_wanted_level }
}

/// Returns true if a vehicle catalog label belongs to a law-enforcement vehicle.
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

// ---------------------------------------------------------------------------
// Body-Hair Preservation (verified GTA VI wardrobe kinds from outfit-lock)
// ---------------------------------------------------------------------------

const fn is_body_hair_kind(kind: u32) -> bool {
    matches!(
        kind,
        0x8C8F_5410 // genitalhair
        | 0xCEAA_17C8 // genitalhaircolor
        | 0xA228_CC57 // bodyhair
        | 0x1A6F_9D53 // bodyhaircolor
        | 0x7751_84B7 // chesthair
        | 0xC551_E613 // chesthaircolor
        | 0x13CF_4B00 // armpithair
        | 0x6F31_50CE // armpithaircolor
        | 0x904B_B7CE // leghair
        | 0x926F_8865 // leghaircolor
    )
}

fn preserve_live_body_hair(
    cur_items: &[Item],
    target_items: &[Item],
    body_hair_kinds: &BTreeMap<u32, u32>,
) -> Vec<Item> {
    let mut merged = target_items.to_vec();
    let mut covered_kinds: BTreeSet<u32> = BTreeSet::new();
    for item in &merged {
        if let Some(&kind) = body_hair_kinds.get(&item.hash) {
            covered_kinds.insert(kind);
        }
    }
    for &item in cur_items {
        if let Some(&kind) = body_hair_kinds.get(&item.hash) {
            if !covered_kinds.contains(&kind)
                && !merged.iter().any(|existing| existing.hash == item.hash)
            {
                merged.push(item);
                covered_kinds.insert(kind);
            }
        }
    }
    merged.sort_unstable_by_key(|i| (i.hash, i.variant));
    merged.dedup();
    merged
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
    items.sort_unstable_by_key(|i| (i.hash, i.variant));
    items.dedup();
    items
}

// ---------------------------------------------------------------------------
// VIper Launcher Key Bindings TOML Seeding
// ---------------------------------------------------------------------------

fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    if cfg.get("keys.seat_stash_quick").is_none() {
        cfg.set("keys.seat_stash_quick", DEFAULT_KEY_SEAT_STASH_QUICK);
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
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_passenger_seat_stash.toml");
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
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_passenger_seat_stash.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// ---------------------------------------------------------------------------
// Safe Memory, Attachment Natives & Outfit Helpers (verified GTA VI 1.0.2.1)
// ---------------------------------------------------------------------------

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

fn plausible(addr: usize) -> bool {
    (0x1_0000..0x7FFF_FFFE_0000).contains(&addr)
}

fn verify_equip_component() -> Option<usize> {
    let mut m = SafeMem::default();
    let addr = game_addr(EQUIP_COMPONENT_RVA);
    let bytes: [u8; 16] = m.get(addr)?;
    (bytes == EQUIP_COMPONENT_SIG).then_some(addr)
}

/// Reads the live right-hand weapon model hash currently held by `ped_ptr`.
fn hand_weapon_model_hash(equip_comp_fn: usize, ped_ptr: usize) -> Option<u64> {
    if equip_comp_fn == 0 || !plausible(ped_ptr) {
        return None;
    }
    let mut m = SafeMem::default();
    let ent_id = m.get::<u32>(ped_ptr + cmd::entity::ID)?;
    // SAFETY: `equip_comp_fn` prologue verified; `ped_ptr` is a live CPed.
    let c25 = unsafe {
        let c25_of: extern "C" fn(u32) -> usize = core::mem::transmute(equip_comp_fn);
        c25_of(ent_id)
    };
    let rec = m.get::<usize>(c25 + C25_CURRENT_RIGHT)?;
    if !plausible(rec) {
        return None;
    }
    let h = m.get::<u32>(rec + 0x18)?;
    let pool = m.get::<usize>(game_addr(cmd::OBJECT_POOL))?;
    if (h & 0x1FFFF) == 0x1FFFF || !plausible(pool) {
        return None;
    }
    let idx = (h & 0x1FFFF) as usize;
    let flags_arr = m.get::<usize>(pool + 40)?;
    let flags = m.get::<u32>(flags_arr + 4 * idx)?;
    let pool_mask = m.get::<u32>(pool + 48)?;
    if (pool_mask & !flags) != 0 || (flags & 0x7FE_0000) != (h & 0xFFFE_0000) {
        return None;
    }
    let base = m.get::<usize>(pool)?;
    let stride = m.get::<u32>(pool + 8)? as usize;
    if !plausible(base) || stride == 0 {
        return None;
    }
    let obj = base + stride * idx;
    if !plausible(obj) {
        return None;
    }
    // SAFETY: verified live object slot in Pool::Objects.
    let model = unsafe { engine::model_of(obj) };
    (model != 0).then_some(model)
}

#[derive(Default)]
struct AttachNatives {
    resolved: bool,
    attach_entity: Option<usize>,
    detach_entity: Option<usize>,
    set_collision: Option<usize>,
    equip_comp_fn: usize,
}

impl AttachNatives {
    fn ensure(&mut self) {
        if self.resolved {
            return;
        }
        self.resolved = true;
        // SAFETY: runs inside VIper's game hook on a verified patched image.
        let idx = unsafe { raw_cmd::index_running_game() };
        let find = |hash: u64| {
            idx.binary_search_by_key(&hash, |e| e.0)
                .ok()
                .map(|i| game_addr(idx[i].1))
        };
        self.attach_entity = find(HASH_ATTACH_ENTITY_TO_ENTITY);
        self.detach_entity = find(HASH_DETACH_ENTITY);
        self.set_collision = find(HASH_SET_ENTITY_COLLISION);
        self.equip_comp_fn = verify_equip_component().unwrap_or(0);
    }

    fn set_entity_collision(&mut self, ent: ScriptHandle, enabled: bool) {
        self.ensure();
        if let Some(handler) = self.set_collision {
            let mut a = Args::new();
            a.handle(ent).bool(enabled).bool(false).bool(false);
            // SAFETY: verified SET_ENTITY_COLLISION (0xF6BA_C473_0990_7DF6) handler.
            unsafe { raw_cmd::invoke(handler, &a, 0) };
        }
    }

    fn attach_to_vehicle(
        &mut self,
        entity: ScriptHandle,
        vehicle: ScriptHandle,
        pos_offset: Vec3,
        rot_deg: Vec3,
    ) -> bool {
        self.ensure();
        let Some(handler) = self.attach_entity else {
            return false;
        };
        let mut a = Args::new();
        // ENTITY::ATTACH_ENTITY_TO_ENTITY (14 slots, 0 ret):
        // (entity1:2, entity2:2, boneIndex:1, pos:2, rotDeg:2,
        //  useSoftPinning:1, collision:1, isPed:1, fixedRot:1, rotationOrder:1)
        a.handle(entity)
            .handle(vehicle)
            .i32(0)
            .vec3(pos_offset)
            .vec3(rot_deg)
            .bool(false)
            .bool(false)
            .bool(false)
            .bool(true)
            .i32(2);
        // SAFETY: verified ATTACH_ENTITY_TO_ENTITY (0x54F8_6920_9464_42C7) 14-slot layout.
        unsafe { raw_cmd::invoke(handler, &a, 0) };
        true
    }

    fn detach_entity(&mut self, ent: ScriptHandle) {
        self.ensure();
        if let Some(handler) = self.detach_entity {
            let mut a = Args::new();
            a.handle(ent).bool(false).bool(false);
            // SAFETY: verified DETACH_ENTITY (0x4071_352C_9B32_1629) handler.
            unsafe { raw_cmd::invoke(handler, &a, 0) };
        }
    }
}

/// Returns `(pos_offset, rot_deg)` for visibly strapping a large firearm onto a motorcycle
/// (slot 0 = left side, slot 1 = right side) or bicycle (slot 0 = frame).
fn strap_mount_transform(category: VehicleCategory, slot_idx: usize) -> (Vec3, Vec3) {
    match category {
        VehicleCategory::Motorcycle => {
            if slot_idx == 0 {
                // Left side rear/saddle strap.
                (Vec3::new(-0.28, -0.32, 0.28), Vec3::new(12.0, 90.0, 0.0))
            } else {
                // Right side rear/saddle strap.
                (Vec3::new(0.28, -0.32, 0.28), Vec3::new(-12.0, -90.0, 180.0))
            }
        }
        VehicleCategory::Bicycle => {
            // Bicycle main frame side strap.
            (Vec3::new(-0.14, -0.10, 0.24), Vec3::new(15.0, 90.0, 0.0))
        }
        VehicleCategory::Car => (Vec3::ZERO, Vec3::ZERO),
    }
}

fn load_body_hair_kinds() -> BTreeMap<u32, u32> {
    let mut m = SafeMem::default();
    let Some(site) = m.get::<[u8; 7]>(game_addr(PIECES_SITE)) else {
        return BTreeMap::new();
    };
    if site != PIECES_SITE_BYTES {
        return BTreeMap::new();
    }
    let Some(t) = m.get::<usize>(game_addr(PIECES_GLOBAL)) else {
        return BTreeMap::new();
    };
    if m.get::<u8>(t + 0x28) != Some(1) {
        return BTreeMap::new();
    }
    let (Some(records), Some(raw_n), Some(groups)) = (
        m.get::<usize>(t + 0x10),
        m.get::<u32>(t + 0x18),
        m.get::<usize>(t + 0x20),
    ) else {
        return BTreeMap::new();
    };
    let n = (raw_n & 0x0FFF_FFFF) as usize;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return BTreeMap::new();
    }

    let mut recs: BTreeMap<u32, usize> = BTreeMap::new();
    for g_idx in 0..n {
        let base = groups + g_idx * 0xD0;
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

    let mut body_hair = BTreeMap::new();
    for (&hash, &rec) in &recs {
        let mut at = Some(rec);
        for _ in 0..8 {
            let Some(r) = at else { break };
            if let Some(k) = m.get::<u32>(r + PIECE_KIND) {
                if k != 0 {
                    if is_body_hair_kind(k) {
                        body_hair.insert(hash, k);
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
    body_hair
}

fn outfit_request_id(o: Outfit) -> [u64; 2] {
    let mut a = Args::new();
    a.u32(o.handle());
    // SAFETY: (u32 outfit) -> 12-byte request id in two slots.
    let r = unsafe { raw_cmd::call(&cmd::OUTFIT_REQUEST_ID, &a, 2) };
    [r.0[0], r.0[1] & 0xFFFF_FFFF]
}

fn outfit_is_loaded(o: Outfit) -> bool {
    let id = outfit_request_id(o);
    let mut a = Args::new();
    a.u64(id[0]).u64(id[1]);
    // SAFETY: (12-byte request id in two slots) -> bool.
    unsafe { raw_cmd::call(&cmd::OUTFIT_REQUEST_IS_LOADED, &a, 1) }.bool()
}

fn apply_outfit_request(o: Outfit, ped: ScriptHandle) -> bool {
    let id = outfit_request_id(o);
    let mut a = Args::new();
    a.handle(ped).u64(id[0]).u64(id[1]).bool(false);
    // SAFETY: (Handle ped, 12-byte request id in two slots, bool) -> bool.
    unsafe { raw_cmd::call(&cmd::PED_APPLY_OUTFIT_REQUEST, &a, 1) }.bool()
}

fn capture_player_outfit(g: &Game<'_>, ped: &Ped<'_>) -> Result<Vec<Item>> {
    let fresh = Outfit::of(g, ped)?;
    let mut items = fresh.items(g);
    fresh.release(g);
    items.sort_unstable_by_key(|i| (i.hash, i.variant));
    items.dedup();
    Ok(items)
}


/// `WeaponInfo* WeaponInfo_FindByHash(u32)` (VIper layout `WEAPON_INFO_FIND`, the lookup VIper's
/// weapon catalog uses), returned only when its bytes match the verified signature.
fn verify_weapon_info_find() -> Option<usize> {
    let site = cmd::WEAPON_INFO_FIND;
    if site.bytes.is_empty() {
        return None;
    }
    let addr = game_addr(site.rva);
    let mut m = SafeMem::default();
    if !m.ok(addr, site.bytes.len()) {
        return None;
    }
    // SAFETY: the whole range was checked committed and readable.
    let live = unsafe { core::slice::from_raw_parts(addr as *const u8, site.bytes.len()) };
    (live == site.bytes).then_some(addr)
}

/// The weapon's carry kind (`*(*(info + WEAPON_INFO_WEAPON) + WEAPON_INFO_DATA) +
/// WEAPON_DATA_CARRY_KIND`, read by the game's own `Inventory_HasCarryRoom`): kinds 1, 2 and 3 take
/// a limited weapon slot, any other kind takes none. `None` if the info isn't loaded.
fn weapon_carry_kind(find_fn: usize, hash: u32) -> Option<u32> {
    if find_fn == 0 {
        return None;
    }
    // SAFETY: `find_fn` matched WEAPON_INFO_FIND's verified bytes; (u32) -> WeaponInfo*.
    let info = unsafe {
        let find: extern "C" fn(u32) -> usize = core::mem::transmute(find_fn);
        find(hash)
    };
    if !plausible(info) {
        return None;
    }
    let mut m = SafeMem::default();
    let weapon = m.get::<usize>(info + cmd::WEAPON_INFO_WEAPON)?;
    if !plausible(weapon) {
        return None;
    }
    let data = m.get::<usize>(weapon + cmd::WEAPON_INFO_DATA)?;
    if !plausible(data) {
        return None;
    }
    m.get::<u32>(data + cmd::WEAPON_DATA_CARRY_KIND)
}

// ---------------------------------------------------------------------------
// Mod State & Persistence
// ---------------------------------------------------------------------------

struct StashState {
    vehicle_mode: VehicleMode,
    block_partner: bool,
    police_spot_strapped: bool,
    stashes: BTreeMap<VehicleKey, VehicleStash>,
    /// Saved wardrobe outfits `#1..#3` (positional; `None` = empty slot).
    saved_outfits: Vec<Option<StashedOutfit>>,
    body_hair_kinds: Option<BTreeMap<u32, u32>>,
    vehicle_names: Option<BTreeMap<u64, String>>,
    leo_vehicle_hashes: Option<BTreeSet<u64>>,
    /// Weapon hash -> (name, group, carry kind) from the game's catalog.
    weapon_catalog: Option<BTreeMap<u32, (String, String, Option<u32>)>>,
    /// The carry kind the game gives pistols (concealable holster slots).
    handgun_kind: Option<u32>,
    /// Verified `WeaponInfo_FindByHash` (0 = not verified).
    weapon_info_find: usize,
    weapon_model_cache: BTreeMap<u32, u64>,
    attach: AttachNatives,
    applying_outfit: bool,
    apply_gen: u64,
    last_block_toast_ms: Option<u64>,
    last_police_sighting_ms: Option<u64>,
    last_menu_refresh_ms: u64,
    watcher: Option<TaskId>,
}

impl Default for StashState {
    fn default() -> Self {
        Self {
            vehicle_mode: VehicleMode::NoTrunkOrTwoSeater,
            block_partner: true,
            police_spot_strapped: true,
            stashes: BTreeMap::new(),
            saved_outfits: alloc::vec![None; MAX_SAVED_OUTFITS],
            body_hair_kinds: None,
            vehicle_names: None,
            leo_vehicle_hashes: None,
            weapon_catalog: None,
            handgun_kind: None,
            weapon_info_find: 0,
            weapon_model_cache: BTreeMap::new(),
            attach: AttachNatives::default(),
            applying_outfit: false,
            apply_gen: 0,
            last_block_toast_ms: None,
            last_police_sighting_ms: None,
            last_menu_refresh_ms: 0,
            watcher: None,
        }
    }
}

impl StashState {
    fn load_from(&mut self, store: &impl StateStore) {
        if let Some(m) = store.get_i64(KEY_VEHICLE_MODE) {
            self.vehicle_mode = VehicleMode::from_i64(m);
        }
        if let Some(b) = store.get_bool(KEY_BLOCK_PARTNER) {
            self.block_partner = b;
        }
        if let Some(p) = store.get_bool(KEY_POLICE_SPOT_STRAPPED) {
            self.police_spot_strapped = p;
        }
        self.saved_outfits = alloc::vec![None; MAX_SAVED_OUTFITS];
        for i in 0..MAX_SAVED_OUTFITS {
            let items_key = format!("{KEY_SAVED_OUTFIT_PREFIX}{i}");
            let model_key = format!("{KEY_SAVED_MODEL_PREFIX}{i}");
            let name_key = format!("{KEY_SAVED_NAME_PREFIX}{i}");
            if let (Some(raw_items), Some(raw_model)) =
                (store.get_str(&items_key), store.get_str(&model_key))
            {
                if let Ok(model_hash) = u64::from_str_radix(raw_model.trim(), 16) {
                    let items = decode_items(&raw_items);
                    if !items.is_empty() {
                        let name = store
                            .get_str(&name_key)
                            .unwrap_or_else(|| format!("Saved Outfit #{}", i + 1));
                        self.saved_outfits[i] = Some(StashedOutfit {
                            name,
                            model: Model::from_hash(model_hash),
                            items,
                        });
                    }
                }
            }
        }
    }

    fn save_to(&self, store: &mut impl StateStore) {
        store.set_i64(KEY_VEHICLE_MODE, self.vehicle_mode.as_i64());
        store.set_bool(KEY_BLOCK_PARTNER, self.block_partner);
        store.set_bool(KEY_POLICE_SPOT_STRAPPED, self.police_spot_strapped);
        for i in 0..MAX_SAVED_OUTFITS {
            let items_key = format!("{KEY_SAVED_OUTFIT_PREFIX}{i}");
            let model_key = format!("{KEY_SAVED_MODEL_PREFIX}{i}");
            let name_key = format!("{KEY_SAVED_NAME_PREFIX}{i}");
            if let Some(Some(o)) = self.saved_outfits.get(i) {
                store.set_str(&items_key, &encode_items(&o.items));
                store.set_str(&model_key, &format!("{:016x}", o.model.hash()));
                store.set_str(&name_key, &o.name);
            } else {
                store.remove_key(&items_key);
                store.remove_key(&model_key);
                store.remove_key(&name_key);
            }
        }
    }

    fn load_settings(&mut self, g: &Game<'_>) {
        let store = g.store();
        self.load_from(&store);
    }

    fn save_settings(&self, g: &Game<'_>) {
        let mut store = g.store();
        self.save_to(&mut store);
    }

    fn ensure_body_hair_kinds(&mut self) -> &BTreeMap<u32, u32> {
        if self.body_hair_kinds.is_none() {
            let kinds = load_body_hair_kinds();
            viper::log!(
                "passenger-seat-stash: indexed {} body/genital hair pieces",
                kinds.len()
            );
            self.body_hair_kinds = Some(kinds);
        }
        self.body_hair_kinds.as_ref().expect("initialized")
    }

    fn ensure_vehicle_caches(&mut self, g: &Game<'_>) {
        if self.vehicle_names.is_none() {
            let mut names = BTreeMap::new();
            let mut leo = BTreeSet::new();
            for vm in g.vehicle_models() {
                let label = vm.label();
                if is_leo_vehicle_label(&label) {
                    leo.insert(vm.model.hash());
                }
                names.insert(vm.model.hash(), label);
            }
            self.vehicle_names = Some(names);
            self.leo_vehicle_hashes = Some(leo);
        }
    }

    fn vehicle_label(&mut self, g: &Game<'_>, model: Model) -> String {
        self.ensure_vehicle_caches(g);
        self.vehicle_names
            .as_ref()
            .and_then(|m| m.get(&model.hash()).cloned())
            .unwrap_or_else(|| format!("Vehicle {:08X}", model.hash() as u32))
    }

    fn is_leo_vehicle(&mut self, g: &Game<'_>, model: Model) -> bool {
        self.ensure_vehicle_caches(g);
        self.leo_vehicle_hashes
            .as_ref()
            .is_some_and(|s| s.contains(&model.hash()))
    }

    fn detect_vehicle_category(&mut self, g: &Game<'_>, veh: &Vehicle<'_>) -> VehicleCategory {
        let model = veh.model().unwrap_or(Model::from_hash(0));
        let label = self.vehicle_label(g, model);
        let wheels = veh.wheel_count().unwrap_or(4);
        let seats = veh.passenger_seats().unwrap_or(0);
        let doors = veh.door_count().unwrap_or(0);
        classify_vehicle_category(&label, wheels, seats, doors)
    }

    fn ensure_weapon_catalog(&mut self, g: &Game<'_>) {
        if self.weapon_catalog.is_some() {
            return;
        }
        self.weapon_info_find = verify_weapon_info_find().unwrap_or(0);
        let mut map = BTreeMap::new();
        for wm in g.weapons() {
            let kind = weapon_carry_kind(self.weapon_info_find, wm.weapon.hash());
            map.insert(wm.weapon.hash(), (wm.label(), wm.group, kind));
        }
        self.handgun_kind = handgun_kind_from(map.values().map(|(_, grp, k)| (grp.as_str(), *k)));
        // One line per group with the carry kinds seen, so the classification can be checked from
        // a player's log.
        let mut by_group: BTreeMap<&str, BTreeSet<Option<u32>>> = BTreeMap::new();
        for (_, grp, k) in map.values() {
            by_group.entry(grp.as_str()).or_default().insert(*k);
        }
        let mut summary = String::new();
        for (grp, kinds) in &by_group {
            summary.push_str(&format!(" [{}: {:?}]", if grp.is_empty() { "?" } else { grp }, kinds));
        }
        viper::log!(
            "passenger-seat-stash: weapon carry kinds (find={}, handgun kind={:?}):{summary}",
            self.weapon_info_find != 0,
            self.handgun_kind
        );
        self.weapon_catalog = Some(map);
    }

    fn weapon_info(&mut self, g: &Game<'_>, weapon: Weapon) -> (String, WeaponSize) {
        self.ensure_weapon_catalog(g);
        let handgun_kind = self.handgun_kind;
        let find_fn = self.weapon_info_find;
        match self.weapon_catalog.as_ref().and_then(|m| m.get(&weapon.hash())) {
            Some((label, group, kind)) => {
                // A weapon whose info wasn't loaded when the catalog was read: read it again now.
                let kind = kind.or_else(|| weapon_carry_kind(find_fn, weapon.hash()));
                (label.clone(), classify_weapon(group, label, kind, handgun_kind))
            }
            None => {
                let kind = weapon_carry_kind(find_fn, weapon.hash());
                let size = classify_weapon("", "", kind, handgun_kind);
                (format!("Weapon {:08X}", weapon.hash()), size)
            }
        }
    }

    fn saved_outfit(&self, slot: usize) -> Option<&StashedOutfit> {
        self.saved_outfits.get(slot).and_then(Option::as_ref)
    }

    fn remove_empty_entry(&mut self, key: VehicleKey) {
        if self
            .stashes
            .get(&key)
            .is_some_and(|s| !s.is_active() && !s.has_any_live_props())
        {
            self.stashes.remove(&key);
        }
    }
}

// ---------------------------------------------------------------------------
// Live Engine Discovery & Prop Helpers
// ---------------------------------------------------------------------------

fn vehicle_key(v: &Vehicle<'_>) -> VehicleKey {
    (v.address(), v.slot())
}

fn resolve_target_vehicle<'g>(g: &'g Game<'g>, max_dist: f32) -> Option<Vehicle<'g>> {
    let me = g.player().ok()?;
    if let Ok(Some(v)) = me.vehicle() {
        let key = vehicle_key(&v);
        return find_live_vehicle(g, key);
    }
    g.nearest_vehicle(max_dist).ok()
}

fn find_live_vehicle<'g>(g: &'g Game<'g>, key: VehicleKey) -> Option<Vehicle<'g>> {
    g.vehicles()
        .into_iter()
        .find(|v| v.address() == key.0 && v.slot() == key.1 && v.is_alive())
}

fn find_live_object<'g>(g: &'g Game<'g>, key: ObjectKey) -> Option<Object<'g>> {
    g.objects()
        .into_iter()
        .find(|o| o.address() == key.0 && o.slot() == key.1 && o.is_alive())
}

fn detach_and_delete_prop(g: &Game<'_>, attach: &mut AttachNatives, prop: Option<ObjectKey>) {
    if let Some(key) = prop {
        if let Some(obj) = find_live_object(g, key) {
            if let Ok(h) = obj.handle() {
                attach.detach_entity(h);
            }
            let _ = obj.delete();
        }
    }
}

fn spawn_strapped_weapon_prop(
    g: &Game<'_>,
    attach: &mut AttachNatives,
    veh: &Vehicle<'_>,
    category: VehicleCategory,
    slot_idx: usize,
    model_hash: Option<u64>,
) -> Option<ObjectKey> {
    let model_hash = model_hash?;
    let veh_h = veh.entity().handle().ok()?;
    let veh_pos = veh.position().ok()?;
    let veh_heading = veh.heading().unwrap_or(0.0);

    let obj = g
        .spawn_object(Model::from_hash(model_hash), veh_pos, veh_heading)
        .ok()?;
    let obj_h = match obj.handle() {
        Ok(h) => h,
        Err(_) => {
            let _ = obj.delete();
            return None;
        }
    };

    let (pos_offset, rot_deg) = strap_mount_transform(category, slot_idx);
    attach.set_entity_collision(obj_h, false);
    if !attach.attach_to_vehicle(obj_h, veh_h, pos_offset, rot_deg) {
        let _ = obj.delete();
        return None;
    }

    viper::log!(
        "passenger-seat-stash: attached strapped weapon prop model={:#x} to {:?} slot={}",
        model_hash,
        category,
        slot_idx
    );
    Some((obj.address(), obj.slot()))
}

fn is_passenger_seat_occupied_by_ped(v: &Vehicle<'_>) -> bool {
    v.occupant(Seat::Passenger(0)).ok().flatten().is_some()
        || !v.is_seat_free(Seat::Passenger(0)).unwrap_or(true)
}

fn ped_relationship_to(g: &Game<'_>, ped: &Ped<'_>, target: &Ped<'_>) -> Option<u32> {
    let h1 = ped.handle().ok()?;
    let h2 = target.handle().ok()?;
    let mut a = Args::new();
    a.handle(h1).handle(h2);
    // SAFETY: verified GTA VI 1.0.2.1 `GET_RELATIONSHIP_BETWEEN_PEDS(Handle, Handle) -> u32`.
    unsafe { g.call_by_hash(NATIVE_GET_RELATIONSHIP_BETWEEN_PEDS, &a, 1) }.map(|r| r.u32())
}

fn discover_partner<'g>(g: &'g Game<'g>) -> Option<Ped<'g>> {
    let me = g.player().ok()?;
    let my_addr = me.entity().address();
    let my_pos = me.position().ok()?;
    let my_model = me.model().ok();

    let ped_alive = |ped: &Ped<'_>| -> bool {
        ped.is_alive() && !ped.death_state().map(|d| d.is_dead()).unwrap_or(false)
    };

    if let Some(res) = unsafe { g.call_by_hash(NATIVE_VI_GET_SECONDARY_PLAYER_PED, &Args::new(), 2) }
    {
        let h = res.handle();
        if let Ok(ent) = g.entity_from_handle(h) {
            if let Some(ped) = ent.as_ped() {
                if ped.entity().address() != my_addr && ped_alive(&ped) {
                    if let Ok(pos) = ped.position() {
                        if my_pos.distance(pos) <= STORY_PARTNER_MAX_RADIUS_M {
                            return Some(ped);
                        }
                    }
                }
            }
        }
    }

    let nearby = g.nearby_peds(PARTNER_FALLBACK_RADIUS_M).ok()?;

    let preferred_model = match my_model {
        Some(m) if m == JASON_MODEL => Some(LUCIA_MODEL),
        Some(m) if m == LUCIA_MODEL => Some(JASON_MODEL),
        _ => None,
    };
    for ped in &nearby {
        if ped.entity().address() == my_addr || !ped_alive(ped) {
            continue;
        }
        let m = ped.model().ok();
        let is_story_partner = match preferred_model {
            Some(pref) => m == Some(pref),
            None => m == Some(LUCIA_MODEL) || m == Some(JASON_MODEL),
        };
        if is_story_partner {
            return Some(*ped);
        }
    }

    let mut fallback: Option<Ped<'g>> = None;
    for ped in &nearby {
        if ped.entity().address() == my_addr || !ped_alive(ped) {
            continue;
        }
        if ped.is_ambient().unwrap_or(true) {
            continue;
        }
        let is_following = ped
            .task_of(TaskKind::FOLLOW)
            .map(|t| t.status(g).is_active())
            .unwrap_or(false);
        if is_following {
            return Some(*ped);
        }
        if fallback.is_none() {
            fallback = Some(*ped);
        }
    }

    fallback
}

/// Checks vehicle eligibility for cars under `VehicleMode`; motorcycles & bicycles are always
/// eligible under their own storage rules.
fn check_vehicle_eligible_or_notify(
    g: &Game<'_>,
    category: VehicleCategory,
    mode: VehicleMode,
    veh: &Vehicle<'_>,
) -> bool {
    if category != VehicleCategory::Car {
        return true;
    }
    let seats = veh.passenger_seats().unwrap_or(0);
    let doors = veh.door_count().unwrap_or(0);
    match evaluate_vehicle_eligibility(mode, seats, doors) {
        VehicleEligibility::Eligible => true,
        VehicleEligibility::NoPassengerSeat => {
            let _ = g.notify("This vehicle has no front passenger seat.");
            false
        }
        VehicleEligibility::HasTrunkOrMultiSeat => {
            let _ = g.notify(
                "This vehicle has a trunk/rear seats — switch Car Vehicle Mode to 'All Vehicles' to use the seat.",
            );
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Outfit Application (async stream + PED_APPLY_OUTFIT_REQUEST)
// ---------------------------------------------------------------------------

fn apply_stashed_outfit(
    g: &Game<'_>,
    state: Rc<RefCell<StashState>>,
    items: Vec<Item>,
    done_msg: String,
) -> Result<()> {
    if items.is_empty() {
        return Err(Error::InvalidArgument("the outfit is empty"));
    }
    let me = g.player()?;
    let ped_handle = me.entity().handle()?;

    let gen = {
        let mut st = state.borrow_mut();
        if st.applying_outfit {
            let _ = g.notify("Already changing outfit — wait a moment.");
            return Ok(());
        }
        st.applying_outfit = true;
        st.apply_gen = st.apply_gen.wrapping_add(1);
        st.apply_gen
    };

    let outfit = Outfit::new(g)?;
    let mut accepted = 0usize;
    for &item in &items {
        if outfit.add(g, item).is_ok() {
            accepted += 1;
        }
    }
    // SAFETY: inside VIper's hook with an outfit handle we own.
    if accepted == 0 || !unsafe { engine::outfit_request(outfit.handle()) } {
        outfit.release(g);
        let mut st = state.borrow_mut();
        if st.apply_gen == gen {
            st.applying_outfit = false;
        }
        let _ = g.notify("Could not stream stashed outfit.");
        return Err(Error::Refused("the game won't stream the outfit"));
    }

    let state_done = Rc::clone(&state);
    g.when(
        APPLY_TIMEOUT_MS,
        move |_| outfit_is_loaded(outfit),
        move |g, loaded| {
            let stale = state_done.borrow().apply_gen != gen;
            if stale {
                outfit.release(g);
                return Ok(());
            }
            if !loaded {
                outfit.release(g);
                state_done.borrow_mut().applying_outfit = false;
                let _ = g.notify("Stashed outfit timed out while streaming.");
                return Ok(());
            }
            let applied =
                g.ped_from_handle(ped_handle).is_some() && apply_outfit_request(outfit, ped_handle);
            g.after(OUTFIT_FREE_DELAY_MS, move |g| {
                outfit.release(g);
                Ok(())
            });
            state_done.borrow_mut().applying_outfit = false;
            if applied {
                let _ = g.notify(&done_msg);
            } else {
                let _ = g.notify("Failed to apply stashed outfit.");
            }
            Ok(())
        },
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Core Gameplay Actions
// ---------------------------------------------------------------------------

/// Saved outfits are managed like a wardrobe: only away from vehicles. At a car you can only change
/// into them, as with a real trunk.
fn wardrobe_blocked_near_vehicle(g: &Game<'_>) -> bool {
    if resolve_target_vehicle(g, INTERACT_RADIUS_M).is_some() {
        let _ = g.notify(TOAST_WARDROBE_AWAY);
        return true;
    }
    false
}

/// Saves the worn outfit into saved wardrobe slot `slot` (`0..MAX_SAVED_OUTFITS`), overwriting it.
/// Only away from vehicles.
fn action_save_wardrobe_outfit(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    slot: usize,
) -> Result<()> {
    if slot >= MAX_SAVED_OUTFITS || wardrobe_blocked_near_vehicle(g) {
        return Ok(());
    }
    let me = g.player()?;
    let my_model = me.model()?;
    let items = capture_player_outfit(g, &me)?;
    if items.is_empty() {
        let _ = g.notify("Could not read your current outfit.");
        return Ok(());
    }
    let n = items.len();
    {
        let mut st = state.borrow_mut();
        st.saved_outfits[slot] = Some(StashedOutfit {
            name: format!("Saved Outfit #{}", slot + 1),
            model: my_model,
            items,
        });
        st.save_settings(g);
    }
    let _ = g.notify(&format!("Saved current outfit as Saved Outfit #{} ({n} pieces)", slot + 1));
    Ok(())
}

/// Clears saved wardrobe slot `slot`. Only away from vehicles.
fn action_clear_wardrobe_outfit(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    slot: usize,
) -> Result<()> {
    if wardrobe_blocked_near_vehicle(g) {
        return Ok(());
    }
    let had = {
        let mut st = state.borrow_mut();
        let had = st.saved_outfits.get_mut(slot).and_then(Option::take).is_some();
        if had {
            st.save_settings(g);
        }
        had
    };
    let _ = g.notify(&if had {
        format!("Cleared Saved Outfit #{}", slot + 1)
    } else {
        format!("Saved Outfit #{} is already empty", slot + 1)
    });
    Ok(())
}

/// Changes into saved wardrobe outfit `slot` from a car's passenger seat. The saved outfit stays
/// saved and the stash is untouched (no clean-up needed). Motorcycles and bicycles carry none.
fn action_change_into_saved_outfit(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    slot: usize,
) -> Result<()> {
    let Some(veh) = resolve_target_vehicle(g, INTERACT_RADIUS_M) else {
        let _ = g.notify("Get in or stand next to a car to change outfits.");
        return Ok(());
    };
    let (mode, category) = {
        let mut st = state.borrow_mut();
        let cat = st.detect_vehicle_category(g, &veh);
        (st.vehicle_mode, cat)
    };
    let max = category.max_outfits();
    if max == 0 {
        let _ = g.notify("Motorcycles and bicycles have no storage for outfits.");
        return Ok(());
    }
    if slot >= max {
        return Ok(());
    }
    if !check_vehicle_eligible_or_notify(g, category, mode, &veh) {
        return Ok(());
    }
    let me = g.player()?;
    let cur_model = me.model()?;
    let Some(target) = state.borrow().saved_outfit(slot).cloned() else {
        let _ = g.notify(&format!(
            "Saved Outfit #{} is empty: save one from the menu away from vehicles.",
            slot + 1
        ));
        return Ok(());
    };
    if target.model != cur_model {
        let _ = g.notify("That outfit was saved on a different character.");
        return Ok(());
    }
    let cur_items = capture_player_outfit(g, &me).unwrap_or_default();
    let items = if cur_items.is_empty() {
        target.items
    } else {
        let mut st = state.borrow_mut();
        let body_hair = st.ensure_body_hair_kinds();
        preserve_live_body_hair(&cur_items, &target.items, body_hair)
    };
    apply_stashed_outfit(
        g,
        Rc::clone(state),
        items,
        format!("Changed into {} from the passenger seat", target.name),
    )
}

/// Checks, a moment after the removal requests, that each stashed weapon really left the player's
/// inventory. A weapon still carried is looked at once more a little later (removals are requests
/// the game applies on a later frame); one the game still kept then is taken back out of the stash
/// (and its strap prop deleted), so nothing is ever duplicated and a stash that didn't happen is
/// reported.
fn verify_removed_later(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    key: VehicleKey,
    hashes: Vec<u32>,
) {
    check_removed_after(g, state, key, hashes, 1);
}

fn check_removed_after(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    key: VehicleKey,
    hashes: Vec<u32>,
    attempt: u32,
) {
    if hashes.is_empty() {
        return;
    }
    let st = Rc::clone(state);
    g.after(REMOVAL_CHECK_MS * u64::from(attempt), move |g| {
        let me = g.player()?;
        let still: Vec<u32> = hashes
            .iter()
            .copied()
            .filter(|&h| me.has_weapon(Weapon::from_hash(h)).unwrap_or(false))
            .collect();
        if still.is_empty() {
            return Ok(());
        }
        if attempt < 2 {
            check_removed_after(g, &st, key, still, attempt + 1);
            return Ok(());
        }
        let mut kept = Vec::new();
        {
            let mut s = st.borrow_mut();
            for h in still {
                let taken = s.stashes.get_mut(&key).and_then(|v| v.take_back(h));
                if let Some(mut w) = taken {
                    let prop = w.prop_obj.take();
                    detach_and_delete_prop(g, &mut s.attach, prop);
                    kept.push(w.name);
                }
            }
            s.remove_empty_entry(key);
        }
        if !kept.is_empty() {
            viper::log!("passenger-seat-stash: game kept {:?} in the inventory; stash undone", kept);
            let _ = g.notify(&format!(
                "The game kept {} on you, so {} not stashed. Try again on foot next to the vehicle.",
                kept.join(", "),
                if kept.len() == 1 { "it was" } else { "they were" }
            ));
        }
        Ok(())
    });
}

/// Puts the weapon in hand on a car's passenger seat, or straps a large firearm to a
/// motorcycle (left/right) or bicycle (frame).
fn action_stash_current_weapon(g: &Game<'_>, state: &Rc<RefCell<StashState>>) -> Result<()> {
    let Some(veh) = resolve_target_vehicle(g, INTERACT_RADIUS_M) else {
        let _ = g.notify("Get on/in or stand next to a vehicle to stash a weapon.");
        return Ok(());
    };
    let (mode, category) = {
        let mut st = state.borrow_mut();
        let cat = st.detect_vehicle_category(g, &veh);
        (st.vehicle_mode, cat)
    };
    if !check_vehicle_eligible_or_notify(g, category, mode, &veh) {
        return Ok(());
    }
    if category == VehicleCategory::Car && is_passenger_seat_occupied_by_ped(&veh) {
        let _ = g.notify(TOAST_SEAT_OCCUPIED);
        return Ok(());
    }

    let me = g.player()?;
    let Some(weapon) = me.weapon_in_hand()? else {
        let _ = g.notify(match category {
            VehicleCategory::Car => "Equip a weapon in your hand first to stash it!",
            _ => "Hold the large firearm you want to strap first!",
        });
        return Ok(());
    };
    let ammo = me.ammo(weapon).unwrap_or(0);
    let key = vehicle_key(&veh);

    let (weapon_name, weapon_size, prop_model_hash) = {
        let mut st = state.borrow_mut();
        let (wname, wsize) = st.weapon_info(g, weapon);
        st.attach.ensure();
        let live_prop_model = hand_weapon_model_hash(st.attach.equip_comp_fn, me.entity().address());
        if let Some(pm) = live_prop_model {
            st.weapon_model_cache.insert(weapon.hash(), pm);
        }
        let cached_model = live_prop_model.or_else(|| st.weapon_model_cache.get(&weapon.hash()).copied());
        (wname, wsize, cached_model)
    };

    // Check the weapon fits before anything leaves the player's inventory.
    if weapon_size == WeaponSize::Tool {
        let _ = g.notify(&format!("{weapon_name} doesn't take a weapon slot — nothing to stash."));
        return Ok(());
    }
    let strap_idx = {
        let st = state.borrow();
        let existing = st.stashes.get(&key);
        match category {
            VehicleCategory::Car => {
                if existing.is_some_and(|s| s.weapons.len() >= MAX_STASHED_WEAPONS) {
                    let _ = g.notify(&format!(
                        "Passenger seat is full ({MAX_STASHED_WEAPONS}/{MAX_STASHED_WEAPONS} weapons)!"
                    ));
                    return Ok(());
                }
                None
            }
            VehicleCategory::Motorcycle | VehicleCategory::Bicycle => {
                if weapon_size != WeaponSize::Large {
                    let _ = g.notify(&format!(
                        "{weapon_name} can't be strapped: {} no storage box, only straps for large firearms.",
                        if category == VehicleCategory::Bicycle { "bicycles have" } else { "motorcycles have" }
                    ));
                    return Ok(());
                }
                let free = existing.map_or(Some(0), VehicleStash::first_free_strap);
                if free.is_none() {
                    let _ = g.notify(if category == VehicleCategory::Bicycle {
                        TOAST_BICYCLE_STRAPPED_FULL
                    } else {
                        TOAST_MOTO_STRAPS_FULL
                    });
                    return Ok(());
                }
                free
            }
        }
    };

    // Spawn & attach the visible strap prop while the weapon model is still loaded (in hand).
    let attached_prop = match strap_idx {
        Some(idx) => {
            let mut st = state.borrow_mut();
            spawn_strapped_weapon_prop(g, &mut st.attach, &veh, category, idx, prop_model_hash)
        }
        None => None,
    };

    if let Err(e) = me.remove_weapon(weapon) {
        viper::log!("passenger-seat-stash: remove_weapon failed: {e:?}");
        let mut st = state.borrow_mut();
        detach_and_delete_prop(g, &mut st.attach, attached_prop);
        let _ = g.notify(&format!("Could not take {weapon_name} from you — nothing was stashed."));
        return Ok(());
    }

    let placement = {
        let mut st = state.borrow_mut();
        let stash = st
            .stashes
            .entry(key)
            .or_insert_with(|| VehicleStash::new(category));
        stash.category = category;
        stash.stash_weapon_auto(
            false,
            StashedWeapon {
                hash: weapon.hash(),
                ammo,
                name: weapon_name.clone(),
                size: weapon_size,
                prop_model_hash,
                prop_obj: attached_prop,
            },
        )
    };

    match placement {
        Ok(WeaponPlacement::CarSeat(idx)) => {
            let _ = g.notify(&format!(
                "Stashed {weapon_name} ({ammo} rds) on passenger seat ({}/{MAX_STASHED_WEAPONS})",
                idx + 1
            ));
        }
        Ok(WeaponPlacement::Strapped(idx)) => {
            let max = category.max_strapped_weapons();
            let used = state
                .borrow()
                .stashes
                .get(&key)
                .map_or(1, VehicleStash::visible_strapped_count);
            let _ = g.notify(&format!(
                "Strapped {weapon_name} ({ammo} rds) to the {} — visible to police! ({used}/{max})",
                strap_name(category, idx)
            ));
        }
        Err(e) => {
            // Shouldn't happen after the checks above; never lose the weapon.
            viper::log!("passenger-seat-stash: stash refused after removal: {e:?}");
            let mut st = state.borrow_mut();
            detach_and_delete_prop(g, &mut st.attach, attached_prop);
            st.remove_empty_entry(key);
            drop(st);
            let _ = me.give_weapon(weapon, ammo);
            let _ = g.notify(&format!("Could not stash {weapon_name} — it was given back."));
            return Ok(());
        }
    }
    ensure_watcher_running(g, state);
    verify_removed_later(g, state, key, alloc::vec![weapon.hash()]);
    Ok(())
}

/// Car passenger seat only: moves every big gun the player carries (long guns that take a weapon
/// slot and can't be concealed) onto the seat. Pistols, melee, thrown weapons and tools that take no
/// slot (binoculars, fishing rod, phone) stay on the player.
fn action_stash_all_big_guns(g: &Game<'_>, state: &Rc<RefCell<StashState>>) -> Result<()> {
    let Some(veh) = resolve_target_vehicle(g, INTERACT_RADIUS_M) else {
        let _ = g.notify("Get in or stand next to a car to stash your big guns.");
        return Ok(());
    };
    let (mode, category) = {
        let mut st = state.borrow_mut();
        let cat = st.detect_vehicle_category(g, &veh);
        (st.vehicle_mode, cat)
    };
    if category != VehicleCategory::Car {
        let _ = g.notify("Only a car's passenger seat holds all your big guns.");
        return Ok(());
    }
    if !check_vehicle_eligible_or_notify(g, category, mode, &veh) {
        return Ok(());
    }
    if is_passenger_seat_occupied_by_ped(&veh) {
        let _ = g.notify(TOAST_SEAT_OCCUPIED);
        return Ok(());
    }
    let me = g.player()?;
    let key = vehicle_key(&veh);
    let mut big = Vec::new();
    {
        let mut st = state.borrow_mut();
        for wm in g.weapons() {
            let w = wm.weapon;
            if w == viper::weapons::HANDS || w == viper::weapons::UNARMED {
                continue;
            }
            if !me.has_weapon(w).unwrap_or(false) {
                continue;
            }
            let (name, size) = st.weapon_info(g, w);
            if size == WeaponSize::Large {
                big.push((w, name));
            }
        }
    }
    if big.is_empty() {
        let _ = g.notify("You aren't carrying any big guns (pistols and tools stay on you).");
        return Ok(());
    }
    let mut stored = Vec::new();
    let mut full = false;
    for (w, name) in big {
        let room = state
            .borrow()
            .stashes
            .get(&key)
            .map_or(MAX_STASHED_WEAPONS, |s| MAX_STASHED_WEAPONS.saturating_sub(s.weapons.len()));
        if room == 0 {
            full = true;
            break;
        }
        let ammo = me.ammo(w).unwrap_or(0);
        if me.remove_weapon(w).is_err() {
            continue;
        }
        let mut st = state.borrow_mut();
        let prop_model_hash = st.weapon_model_cache.get(&w.hash()).copied();
        let stash = st
            .stashes
            .entry(key)
            .or_insert_with(|| VehicleStash::new(category));
        stash.category = category;
        let ok = stash
            .stash_weapon_auto(
                false,
                StashedWeapon {
                    hash: w.hash(),
                    ammo,
                    name,
                    size: WeaponSize::Large,
                    prop_model_hash,
                    prop_obj: None,
                },
            )
            .is_ok();
        drop(st);
        if ok {
            stored.push(w.hash());
        } else {
            let _ = me.give_weapon(w, ammo);
        }
    }
    let n = stored.len();
    if n > 0 {
        ensure_watcher_running(g, state);
    }
    verify_removed_later(g, state, key, stored);
    let total = state.borrow().stashes.get(&key).map_or(0, |s| s.weapons.len());
    let _ = g.notify(&if full {
        format!("Stashed {n} big guns on the passenger seat (seat full: {total}/{MAX_STASHED_WEAPONS})")
    } else {
        format!("Stashed {n} big {} on the passenger seat ({total} stored)", if n == 1 { "gun" } else { "guns" })
    });
    Ok(())
}

fn action_retrieve_stashed_weapon(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    from_strap: bool,
    slot_idx: usize,
) -> Result<()> {
    let Some(veh) = resolve_target_vehicle(g, INTERACT_RADIUS_M) else {
        let _ = g.notify("Get on/in or stand next to your vehicle to retrieve a weapon.");
        return Ok(());
    };
    let key = vehicle_key(&veh);
    let me = g.player()?;

    let retrieved = {
        let mut st = state.borrow_mut();
        let cat = st.stashes.get(&key).map_or(VehicleCategory::Car, |s| s.category);
        let res = match st.stashes.get_mut(&key) {
            Some(stash) if from_strap => stash.retrieve_strapped_weapon(slot_idx),
            Some(stash) => stash.retrieve_weapon(slot_idx),
            None => Err(StashError::SlotEmpty),
        };
        if let Ok(ref w) = res {
            detach_and_delete_prop(g, &mut st.attach, w.prop_obj);
            st.remove_empty_entry(key);
        }
        res.map(|w| (w, cat))
    };

    match retrieved {
        Ok((w, cat)) => {
            let _ = me.give_weapon(Weapon::from_hash(w.hash), w.ammo);
            let place = if from_strap { strap_name(cat, slot_idx) } else { "passenger seat" };
            let _ = g.notify(&format!("Retrieved {} ({} rds) from the {place}", w.name, w.ammo));
        }
        Err(_) => {
            let _ = g.notify("That weapon slot is empty.");
        }
    }
    Ok(())
}

/// Cleans up the target vehicle (car seat, or bike straps): returns all stashed & strapped weapons
/// to the player's inventory, deletes strap props, and lets the partner board (for cars).
fn action_clean_up_car(g: &Game<'_>, state: &Rc<RefCell<StashState>>) -> Result<()> {
    let me = g.player()?;
    let player_in_veh = me.vehicle().ok().flatten();
    let target_veh = player_in_veh
        .or_else(|| resolve_target_vehicle(g, INTERACT_RADIUS_M))
        .or_else(|| {
            let my_pos = me.position().ok()?;
            let keys: Vec<VehicleKey> = state
                .borrow()
                .stashes
                .iter()
                .filter(|(_, s)| s.is_active())
                .map(|(k, _)| *k)
                .collect();
            let mut best: Option<(f32, Vehicle<'_>)> = None;
            for k in keys {
                if let Some(v) = find_live_vehicle(g, k) {
                    if let Ok(pos) = v.position() {
                        let d = my_pos.distance(pos);
                        if d <= CLEANUP_SEARCH_RADIUS_M && best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, v));
                        }
                    }
                }
            }
            best.map(|(_, v)| v)
        });

    let Some(veh) = target_veh else {
        let _ = g.notify("No stashed vehicle nearby to clean up.");
        return Ok(());
    };
    let key = vehicle_key(&veh);

    let (cleanup, category) = {
        let mut st = state.borrow_mut();
        let cat = match st.stashes.get(&key) {
            Some(s) => s.category,
            None => st.detect_vehicle_category(g, &veh),
        };
        let res = match st.stashes.get_mut(&key) {
            Some(stash) => stash.clean_up(),
            None => Err(StashError::AlreadyClean),
        };
        if let Ok(ref cleaned) = res {
            for &prop in &cleaned.removed_props {
                detach_and_delete_prop(g, &mut st.attach, Some(prop));
            }
            st.stashes.remove(&key);
        }
        (res, cat)
    };

    match cleanup {
        Ok(res) => {
            let gun_count = res.returned_weapons.len();
            for w in &res.returned_weapons {
                let _ = me.give_weapon(Weapon::from_hash(w.hash), w.ammo);
            }
            match category {
                VehicleCategory::Car => {
                    let mut invited_partner = false;
                    if player_in_veh.is_some_and(|pv| vehicle_key(&pv) == key) {
                        if let Some(partner) = discover_partner(g) {
                            if partner.vehicle().ok().flatten().is_none() {
                                if let (Ok(vp), Ok(pp)) = (veh.position(), partner.position()) {
                                    if vp.distance(pp) <= PARTNER_INVITE_RADIUS_M {
                                        let _ = partner.enter_vehicle(
                                            &veh,
                                            Seat::Passenger(0),
                                            Gait::Run,
                                            Some(15_000),
                                        );
                                        invited_partner = true;
                                    }
                                }
                            }
                        }
                    }
                    let _ = g.notify(&format!(
                        "Cleaned up car (returned {gun_count} guns) — {}",
                        if invited_partner { "partner is hopping in!" } else { "passenger seat is clear!" }
                    ));
                }
                VehicleCategory::Motorcycle => {
                    let _ = g.notify(&format!(
                        "Unstrapped {gun_count} {} from the motorcycle",
                        if gun_count == 1 { "firearm" } else { "firearms" }
                    ));
                }
                VehicleCategory::Bicycle => {
                    let _ = g.notify(&format!(
                        "Cleaned up bicycle (unstrapped {gun_count} {}) — frame clear!",
                        if gun_count == 1 { "firearm" } else { "firearms" }
                    ));
                }
            }
        }
        Err(_) => {
            let _ = g.notify(match category {
                VehicleCategory::Motorcycle => "Motorcycle straps are already empty!",
                VehicleCategory::Bicycle => "Bicycle frame strap is already empty!",
                VehicleCategory::Car => "Passenger seat is already clean!",
            });
        }
    }
    Ok(())
}

/// `Alt+S`: opens the stash menu, where each outfit and weapon is picked individually. It never
/// stashes or cleans up anything by itself.
fn action_quick_shortcut(g: &Game<'_>, _state: &Rc<RefCell<StashState>>) -> Result<()> {
    g.open_menu();
    Ok(())
}

// ---------------------------------------------------------------------------
// Background Monitor: Partner Seat-Blocking & Police Strapped-Gun Sighting
// ---------------------------------------------------------------------------

fn ensure_watcher_running(g: &Game<'_>, state: &Rc<RefCell<StashState>>) {
    if state.borrow().watcher.is_some() {
        return;
    }
    let st_tick = Rc::clone(state);
    let id = g.every(WATCH_INTERVAL_MS, move |g| {
        watch_active_stashes(g, &st_tick);
        Ok(Flow::Continue)
    });
    state.borrow_mut().watcher = Some(id);
}

fn watch_active_stashes(g: &Game<'_>, state: &Rc<RefCell<StashState>>) {
    let (block_enabled, police_spot_enabled, active_entries) = {
        let st = state.borrow();
        let entries: Vec<(VehicleKey, VehicleCategory, usize)> = st
            .stashes
            .iter()
            .filter(|(_, s)| s.is_active())
            .map(|(k, s)| (*k, s.category, s.visible_strapped_count()))
            .collect();
        (st.block_partner, st.police_spot_strapped, entries)
    };

    if active_entries.is_empty() {
        return;
    }

    let me = g.player().ok();
    let my_addr = me.as_ref().map(|p| p.entity().address()).unwrap_or(0);
    let my_pos = me.as_ref().and_then(|p| p.position().ok());
    let my_veh_key = me
        .as_ref()
        .and_then(|p| p.vehicle().ok().flatten())
        .map(|v| vehicle_key(&v));

    let partner = discover_partner(g);
    let partner_pos = partner.as_ref().and_then(|p| p.position().ok());
    let partner_entering = partner
        .as_ref()
        .and_then(|p| p.task_of(TaskKind::ENTER_VEHICLE).ok())
        .map(|t| t.status(g).is_active())
        .unwrap_or(false);
    let now_ms = g.now_ms();

    let mut dead_keys = Vec::new();
    let mut active_strapped_bike: Option<(Vec3, usize)> = None;

    for (key, category, strapped_count) in active_entries {
        let Some(veh) = find_live_vehicle(g, key) else {
            dead_keys.push(key);
            continue;
        };

        // Track if player is riding or standing next to a bike with visible strapped firearms.
        if strapped_count > 0 && category != VehicleCategory::Car {
            if let Ok(vp) = veh.position() {
                let riding = my_veh_key == Some(key);
                let near = my_pos.is_some_and(|mp| mp.distance(vp) <= BIKE_PROXIMITY_FOR_POLICE_M);
                if riding || near {
                    active_strapped_bike = Some((vp, strapped_count));
                }
            }
        }

        // Partner seat-blocking applies to cars only (motorcycles/bicycles don't block seats).
        if category != VehicleCategory::Car || !block_enabled {
            continue;
        }
        let occupant = veh.occupant(Seat::Passenger(0)).ok().flatten();
        let passenger_is_non_player = occupant
            .as_ref()
            .is_some_and(|p| p.entity().address() != my_addr);
        let seat_is_free =
            occupant.is_none() && veh.is_seat_free(Seat::Passenger(0)).unwrap_or(false);
        let partner_near = match (partner_pos, veh.position().ok()) {
            (Some(pp), Some(vp)) => pp.distance(vp) <= PARTNER_BOARD_CHECK_RADIUS_M,
            _ => false,
        };
        let last_toast = state.borrow().last_block_toast_ms;

        match evaluate_partner_block(
            block_enabled,
            true,
            passenger_is_non_player,
            partner_entering,
            partner_near,
            seat_is_free,
            now_ms,
            last_toast,
        ) {
            PartnerBlockAction::None => {}
            PartnerBlockAction::EjectPassenger { notify } => {
                if let Some(ped) = occupant {
                    let _ = ped.clear_tasks();
                    let _ = ped.leave_vehicle(&veh);
                }
                if notify {
                    state.borrow_mut().last_block_toast_ms = Some(now_ms);
                    let _ = g.notify(TOAST_PARTNER_BLOCKED);
                }
            }
            PartnerBlockAction::CancelBoarding { notify } => {
                if let Some(ref p) = partner {
                    if let Ok(t) = p.task_of(TaskKind::ENTER_VEHICLE) {
                        t.cancel(g);
                    }
                    let _ = p.clear_tasks();
                    let _ = p.stand_still(Some(1_500));
                }
                if notify {
                    state.borrow_mut().last_block_toast_ms = Some(now_ms);
                    let _ = g.notify(TOAST_PARTNER_BLOCKED);
                }
            }
        }
    }

    // Police armed-sighting check for visibly strapped large firearms on motorcycles/bicycles.
    if police_spot_enabled {
        if let (Some(me), Some((bike_pos, strapped_count))) = (me, active_strapped_bike) {
            check_police_strapped_gun_sighting(g, state, &me, bike_pos, strapped_count, now_ms);
        }
    }

    if !dead_keys.is_empty() {
        let mut st = state.borrow_mut();
        for key in dead_keys {
            if let Some(mut removed) = st.stashes.remove(&key) {
                for prop in removed.take_props() {
                    detach_and_delete_prop(g, &mut st.attach, Some(prop));
                }
            }
        }
    }
}

fn check_police_strapped_gun_sighting(
    g: &Game<'_>,
    state: &Rc<RefCell<StashState>>,
    me: &Player<'_>,
    bike_pos: Vec3,
    strapped_count: usize,
    now_ms: u64,
) {
    let last_sighting = state.borrow().last_police_sighting_ms;
    if last_sighting.is_some_and(|prev| now_ms.saturating_sub(prev) < POLICE_SIGHTING_COOLDOWN_MS) {
        return;
    }

    let wanted = me.wanted_level().unwrap_or(0);
    let ignored = me.ignored_by_police().unwrap_or(false);
    if ignored {
        return;
    }

    let Ok(nearby) = g.nearby_peds(POLICE_SIGHTING_RADIUS_M) else {
        return;
    };
    let my_addr = me.entity().address();

    let mut spotting_officer: Option<Ped<'_>> = None;
    let mut officer_alert = false;

    for ped in nearby {
        if ped.entity().address() == my_addr
            || !ped.is_alive()
            || ped.death_state().is_ok_and(|d| d.is_dead())
        {
            continue;
        }
        let Ok(ped_pos) = ped.position() else { continue };
        let dist = ped_pos.distance(bike_pos);
        if dist > POLICE_SIGHTING_RADIUS_M || (ped_pos.z - bike_pos.z).abs() > 6.0 {
            continue;
        }

        // Identify law-enforcement ped (LEO model hash or riding in a police vehicle).
        let model_is_leo = ped
            .model()
            .ok()
            .is_some_and(|m| LEO_MODEL_HASHES.contains(&m.hash()));
        let in_leo_veh = ped
            .vehicle()
            .ok()
            .flatten()
            .and_then(|v| v.model().ok())
            .is_some_and(|m| state.borrow_mut().is_leo_vehicle(g, m));
        if !model_is_leo && !in_leo_veh {
            continue;
        }

        // Forward-hemisphere line-of-sight check (within 6m always spotted; 6..22m within forward view).
        let in_sight = if dist <= 6.0 {
            true
        } else if let Ok([_, fwd, _]) = ped.basis() {
            let to_bike = bike_pos - ped_pos;
            let horiz_len = to_bike.x * to_bike.x + to_bike.y * to_bike.y;
            if horiz_len > 0.01 {
                let dot = fwd.x * to_bike.x + fwd.y * to_bike.y;
                dot > -0.15 * dist
            } else {
                true
            }
        } else {
            true
        };
        if !in_sight {
            continue;
        }

        let is_fighting = ped
            .task_of(TaskKind::FIGHT)
            .is_ok_and(|t| t.status(g).is_active());
        let is_shooting = ped
            .task_of(TaskKind::SHOOT)
            .is_ok_and(|t| t.status(g).is_active());
        let rel = ped_relationship_to(g, &ped, me);
        let hostile_rel = matches!(rel, Some(REL_DISLIKE | REL_HATE));
        let armed_on_foot = ped.vehicle().ok().flatten().is_none() && ped.is_armed().unwrap_or(false);

        let alert = wanted > 0 || is_fighting || is_shooting || hostile_rel || armed_on_foot;
        spotting_officer = Some(ped);
        officer_alert = alert;
        if alert {
            break;
        }
    }

    if let PoliceSightingAction::SpotAndEscalate { new_wanted_level } = evaluate_police_sighting(
        true,
        strapped_count,
        true,
        ignored,
        wanted,
        spotting_officer.is_some(),
        officer_alert,
        now_ms,
        last_sighting,
    ) {
        state.borrow_mut().last_police_sighting_ms = Some(now_ms);
        if new_wanted_level > wanted {
            let _ = me.set_wanted_level(new_wanted_level);
        }
        if let Some(officer) = spotting_officer {
            if officer.vehicle().ok().flatten().is_none() {
                let _ = officer.face(&me.entity(), Some(1_500));
            }
        }
        let _ = g.notify(TOAST_POLICE_SPOTTED_GUN);
    }
}

// ---------------------------------------------------------------------------
// Standardized Mod Menu UI (Context-Aware: Car / Motorcycle / Bicycle / On Foot)
// ---------------------------------------------------------------------------

/// What a main-page row does; the page is built from a layout that depends on the vehicle nearby,
/// and a selection is looked up in the layout that was last shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MainRow {
    Status,
    /// Car: change into saved outfits #1-#3 (submenu).
    ChangeOutfit,
    /// Car: the seat arsenal (submenu).
    SeatWeapons,
    /// Motorcycle / bicycle: strap the large firearm in hand.
    StrapInHand,
    /// Motorcycle / bicycle: strapped firearms (submenu).
    Straps,
    CleanUp,
    /// Away from vehicles only: save / clear saved outfits (submenu).
    Wardrobe,
    VehicleMode,
    BlockPartner,
    PoliceSpot,
}

/// What a row of the car's seat-arsenal page does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeaponRow {
    Info,
    StashInHand,
    StashAllBig,
    Take(usize),
}

/// Pure main-page layout: `None` = no vehicle in reach.
fn main_layout(category: Option<VehicleCategory>) -> Vec<MainRow> {
    let mut rows = alloc::vec![MainRow::Status];
    match category {
        Some(VehicleCategory::Car) => {
            rows.extend([MainRow::ChangeOutfit, MainRow::SeatWeapons, MainRow::CleanUp]);
        }
        Some(VehicleCategory::Motorcycle | VehicleCategory::Bicycle) => {
            rows.extend([MainRow::StrapInHand, MainRow::Straps, MainRow::CleanUp]);
        }
        None => rows.push(MainRow::Wardrobe),
    }
    rows.extend([MainRow::VehicleMode, MainRow::BlockPartner, MainRow::PoliceSpot]);
    rows
}

struct StashMenu {
    state: Rc<RefCell<StashState>>,
    main_layout: Vec<MainRow>,
    weapon_layout: Vec<WeaponRow>,
}

impl StashMenu {
    fn target_category(&self, g: &Game<'_>) -> Option<(VehicleKey, VehicleCategory)> {
        let veh = resolve_target_vehicle(g, INTERACT_RADIUS_M)?;
        let cat = self.state.borrow_mut().detect_vehicle_category(g, &veh);
        Some((vehicle_key(&veh), cat))
    }

    fn build_main_rows(&mut self, g: &Game<'_>) -> Vec<Row> {
        let target = resolve_target_vehicle(g, INTERACT_RADIUS_M);
        let mut st = self.state.borrow_mut();

        let (category, status_label, status_detail, stash) = match target {
            Some(veh) => {
                let model = veh.model().unwrap_or(Model::from_hash(0));
                let vname = st.vehicle_label(g, model);
                let cat = st.detect_vehicle_category(g, &veh);
                let seat_occ = cat == VehicleCategory::Car && is_passenger_seat_occupied_by_ped(&veh);
                let stash = st
                    .stashes
                    .get(&vehicle_key(&veh))
                    .cloned()
                    .unwrap_or_else(|| VehicleStash::new(cat));
                let seat_txt = stash.seat_status_text(seat_occ);
                let prefix = match cat {
                    VehicleCategory::Car => "Vehicle",
                    VehicleCategory::Motorcycle => "Motorcycle",
                    VehicleCategory::Bicycle => "Bicycle",
                };
                let detail = match cat {
                    VehicleCategory::Car => format!("Seat: {seat_txt}"),
                    _ => seat_txt,
                };
                (Some(cat), format!("{prefix}: {vname}"), detail, stash)
            }
            None => (
                None,
                String::from("Vehicle: None nearby"),
                String::from("On foot"),
                VehicleStash::new(VehicleCategory::Car),
            ),
        };

        let layout = main_layout(category);
        let mut rows = Vec::with_capacity(layout.len());
        for &r in &layout {
            rows.push(match r {
                MainRow::Status => Row::action(status_label.clone()).detail(status_detail.clone()).description(
                    match category {
                        Some(c) => format!("Mode: {} (within 4.5m).", c.short_label()),
                        None => String::from("Stand next to (or sit in) a vehicle to use it as a stash."),
                    },
                ),
                MainRow::ChangeOutfit => Row::submenu("Change Outfit (Saved #1-#3)")
                    .detail(format!(
                        "{} ready",
                        (0..MAX_SAVED_OUTFITS).filter(|&i| st.saved_outfit(i).is_some()).count()
                    ))
                    .description("Change into one of your saved outfits, like at a trunk. Save outfits from this menu away from vehicles."),
                MainRow::SeatWeapons => Row::submenu("Seat Arsenal")
                    .detail(format!("{} stored", stash.weapons.len()))
                    .description("Stash the weapon in hand or all your big guns on the passenger seat, and take any one back."),
                MainRow::StrapInHand => Row::action("Strap Large Firearm in Hand")
                    .detail(format!(
                        "{}/{}",
                        stash.visible_strapped_count(),
                        stash.category.max_strapped_weapons()
                    ))
                    .description(if stash.category == VehicleCategory::Bicycle {
                        "Strap the rifle/shotgun you hold to the bicycle frame (visible to police!)."
                    } else {
                        "Strap the rifle/shotgun you hold to a free side of the motorcycle (visible to police!). No storage box."
                    }),
                MainRow::Straps => Row::submenu("Strapped Firearms")
                    .detail(format!("{} strapped", stash.visible_strapped_count()))
                    .description("Take a strapped firearm back with its saved ammo."),
                MainRow::CleanUp => Row::action(match category {
                    Some(VehicleCategory::Motorcycle) => "Unstrap All (Motorcycle)",
                    Some(VehicleCategory::Bicycle) => "Unstrap (Bicycle)",
                    _ => "Clean Up Car (Clear Seat for Partner)",
                })
                .detail(if stash.is_active() { "Take All" } else { "Clear" })
                .description("Take every stashed or strapped weapon back and clear the vehicle."),
                MainRow::Wardrobe => Row::submenu("Saved Outfits (Wardrobe)")
                    .detail(format!(
                        "{}/{MAX_SAVED_OUTFITS}",
                        st.saved_outfits.iter().filter(|o| o.is_some()).count()
                    ))
                    .description("Save what you wear into slots #1-#3 (only away from vehicles). Cars let you change into them."),
                MainRow::VehicleMode => Row::action("Car Vehicle Mode")
                    .detail(st.vehicle_mode.label())
                    .description("For cars: toggle between No-Trunk / 2-Seaters (default) and All Vehicles with a passenger seat."),
                MainRow::BlockPartner => Row::toggle("Block Partner While Car Stash Active", st.block_partner)
                    .description("Prevent your partner from boarding a car's passenger seat until you Clean Up Car."),
                MainRow::PoliceSpot => Row::toggle("Police Spot Strapped Guns", st.police_spot_strapped)
                    .description("Nearby alert/searching police (<=22m) spot large firearms strapped to motorcycles & bicycles."),
            });
        }
        drop(st);
        self.main_layout = layout;
        rows
    }

    fn build_outfit_rows(&self, g: &Game<'_>) -> Vec<Row> {
        if self.target_category(g).map(|(_, c)| c) != Some(VehicleCategory::Car) {
            return alloc::vec![Row::action("Get In or Next to a Car")
                .detail("N/A")
                .description("Only a car's passenger seat carries your saved outfits.")];
        }
        let st = self.state.borrow();
        (0..MAX_SAVED_OUTFITS)
            .map(|idx| match st.saved_outfit(idx) {
                Some(o) => Row::action(format!("Change into Saved Outfit #{}", idx + 1))
                    .detail(format!("{} pieces", o.items.len()))
                    .description("Wear this saved outfit from the passenger seat. It stays saved; nothing needs cleaning up."),
                None => Row::action(format!("Saved Outfit #{} (Empty)", idx + 1))
                    .detail("--")
                    .description("Save outfits from this menu away from vehicles (Saved Outfits)."),
            })
            .collect()
    }

    fn build_wardrobe_rows(&self, g: &Game<'_>) -> Vec<Row> {
        if resolve_target_vehicle(g, INTERACT_RADIUS_M).is_some() {
            return alloc::vec![Row::action("Step Away From the Vehicle")
                .detail("N/A")
                .description(TOAST_WARDROBE_AWAY)];
        }
        let st = self.state.borrow();
        let mut rows = Vec::with_capacity(MAX_SAVED_OUTFITS * 2);
        for idx in 0..MAX_SAVED_OUTFITS {
            let detail = match st.saved_outfit(idx) {
                Some(o) => format!("{} pieces", o.items.len()),
                None => String::from("Empty"),
            };
            rows.push(
                Row::action(format!("Save Current Outfit as #{}", idx + 1))
                    .detail(detail)
                    .description(format!("Overwrite saved outfit #{} with what you wear.", idx + 1)),
            );
        }
        for idx in 0..MAX_SAVED_OUTFITS {
            rows.push(
                Row::action(format!("Clear Saved Outfit #{}", idx + 1))
                    .detail(if st.saved_outfit(idx).is_some() { "Saved" } else { "Empty" })
                    .description("Forget this saved outfit."),
            );
        }
        rows
    }

    fn build_weapon_rows(&mut self, g: &Game<'_>) -> Vec<Row> {
        let target = self.target_category(g);
        let mut layout = Vec::new();
        let mut rows = Vec::new();
        match target {
            Some((key, VehicleCategory::Car)) => {
                let stash = self.state.borrow().stashes.get(&key).cloned();
                let n = stash.as_ref().map_or(0, |s| s.weapons.len());
                layout.push(WeaponRow::StashInHand);
                rows.push(
                    Row::action("Stash Weapon in Hand")
                        .detail(format!("{n} stored"))
                        .description("Put the weapon you are holding on the passenger seat."),
                );
                layout.push(WeaponRow::StashAllBig);
                rows.push(
                    Row::action("Store All Big Guns")
                        .detail(format!("max {MAX_STASHED_WEAPONS}"))
                        .description("Leave your long guns (rifles, shotguns, snipers, heavy) on the seat. Pistols, melee and tools like binoculars or the fishing rod stay on you."),
                );
                for (i, w) in stash.iter().flat_map(|s| s.weapons.iter()).enumerate() {
                    layout.push(WeaponRow::Take(i));
                    rows.push(
                        Row::action(format!("Take {}", w.name))
                            .detail(format!("{} rds", w.ammo))
                            .description("Take only this weapon and its saved ammo; everything else stays on the seat."),
                    );
                }
                if n == 0 {
                    layout.push(WeaponRow::Info);
                    rows.push(
                        Row::action("Seat Is Empty")
                            .detail("--")
                            .description("Stash the weapon in hand or all your big guns above."),
                    );
                }
            }
            _ => {
                layout.push(WeaponRow::Info);
                rows.push(
                    Row::action("Get In or Next to a Car")
                        .detail("N/A")
                        .description("The seat arsenal is a car's passenger seat."),
                );
            }
        }
        self.weapon_layout = layout;
        rows
    }

    fn build_strap_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let Some((key, cat)) = self.target_category(g).filter(|(_, c)| *c != VehicleCategory::Car)
        else {
            return alloc::vec![Row::action("Get On or Next to a Motorcycle or Bicycle")
                .detail("N/A")
                .description("Straps are on motorcycles (2) and bicycles (1).")];
        };
        let stash = self.state.borrow().stashes.get(&key).cloned();
        (0..cat.max_strapped_weapons())
            .map(|idx| {
                let place = strap_name(cat, idx);
                match stash.as_ref().and_then(|s| s.straps[idx].as_ref()) {
                    Some(w) => Row::action(format!("Unstrap {} ({place})", w.name))
                        .detail(format!("{} rds (Visible)", w.ammo))
                        .description("Take this strapped firearm back with its saved ammo."),
                    None => Row::action(format!("Empty ({place})"))
                        .detail("--")
                        .description("Hold a rifle or shotgun and use Strap Large Firearm in Hand."),
                }
            })
            .collect()
    }

    fn refresh_current_page(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let Some(page_id) = menu.page().map(|p| p.id) else {
            return;
        };
        let rows = match page_id {
            PAGE_MAIN => self.build_main_rows(g),
            PAGE_OUTFITS => self.build_outfit_rows(g),
            PAGE_WEAPONS => self.build_weapon_rows(g),
            PAGE_STRAPS => self.build_strap_rows(g),
            PAGE_WARDROBE => self.build_wardrobe_rows(g),
            _ => return,
        };
        if let Some(page) = menu.page_mut() {
            page.set_rows(rows);
        }
    }

    fn select_main(&mut self, g: &Game<'_>, menu: &mut Menu, row: usize) -> Result<()> {
        let Some(&choice) = self.main_layout.get(row) else {
            return Ok(());
        };
        match choice {
            MainRow::Status => {}
            MainRow::ChangeOutfit => {
                let rows = self.build_outfit_rows(g);
                menu.push(Page::new(PAGE_OUTFITS, "Change Outfit", rows));
                return Ok(());
            }
            MainRow::SeatWeapons => {
                let rows = self.build_weapon_rows(g);
                menu.push(Page::new(PAGE_WEAPONS, "Seat Arsenal", rows));
                return Ok(());
            }
            MainRow::Straps => {
                let rows = self.build_strap_rows(g);
                menu.push(Page::new(PAGE_STRAPS, "Strapped Firearms", rows));
                return Ok(());
            }
            MainRow::Wardrobe => {
                let rows = self.build_wardrobe_rows(g);
                menu.push(Page::new(PAGE_WARDROBE, "Saved Outfits (Wardrobe)", rows));
                return Ok(());
            }
            MainRow::StrapInHand => action_stash_current_weapon(g, &self.state)?,
            MainRow::CleanUp => action_clean_up_car(g, &self.state)?,
            MainRow::VehicleMode => {
                let next = {
                    let mut st = self.state.borrow_mut();
                    st.vehicle_mode = st.vehicle_mode.toggle();
                    st.save_settings(g);
                    st.vehicle_mode
                };
                let _ = g.notify(&format!("Car Vehicle Mode: {}", next.label()));
            }
            MainRow::BlockPartner => {
                let on = {
                    let mut st = self.state.borrow_mut();
                    st.block_partner = !st.block_partner;
                    st.save_settings(g);
                    st.block_partner
                };
                let _ = g.notify(if on { "Partner seat-blocking: ON" } else { "Partner seat-blocking: OFF" });
            }
            MainRow::PoliceSpot => {
                let on = {
                    let mut st = self.state.borrow_mut();
                    st.police_spot_strapped = !st.police_spot_strapped;
                    st.save_settings(g);
                    st.police_spot_strapped
                };
                let _ = g.notify(if on {
                    "Police Spot Strapped Guns: ON"
                } else {
                    "Police Spot Strapped Guns: OFF"
                });
            }
        }
        self.refresh_current_page(g, menu);
        Ok(())
    }
}

impl MenuHandler for StashMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        self.state.borrow_mut().last_menu_refresh_ms = g.now_ms();
        let rows = self.build_main_rows(g);
        Ok(Page::new(PAGE_MAIN, format!("Passenger Seat Stash v{MOD_VERSION}"), rows))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        let Event::Selected { page, row } = event else {
            return Ok(());
        };
        match page {
            PAGE_MAIN => return self.select_main(g, menu, row),
            PAGE_OUTFITS => {
                if row < MAX_SAVED_OUTFITS {
                    action_change_into_saved_outfit(g, &self.state, row)?;
                }
            }
            PAGE_WARDROBE => {
                if row < MAX_SAVED_OUTFITS {
                    action_save_wardrobe_outfit(g, &self.state, row)?;
                } else if row < MAX_SAVED_OUTFITS * 2 {
                    action_clear_wardrobe_outfit(g, &self.state, row - MAX_SAVED_OUTFITS)?;
                }
            }
            PAGE_WEAPONS => match self.weapon_layout.get(row).copied() {
                Some(WeaponRow::StashInHand) => action_stash_current_weapon(g, &self.state)?,
                Some(WeaponRow::StashAllBig) => action_stash_all_big_guns(g, &self.state)?,
                Some(WeaponRow::Take(i)) => action_retrieve_stashed_weapon(g, &self.state, false, i)?,
                Some(WeaponRow::Info) | None => {}
            },
            PAGE_STRAPS => {
                if row < MAX_STRAPS {
                    action_retrieve_stashed_weapon(g, &self.state, true, row)?;
                }
            }
            _ => {}
        }
        self.refresh_current_page(g, menu);
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let now = g.now_ms();
        let should_refresh = {
            let mut st = self.state.borrow_mut();
            if now.saturating_sub(st.last_menu_refresh_ms) >= MENU_REFRESH_MS {
                st.last_menu_refresh_ms = now;
                true
            } else {
                false
            }
        };
        if should_refresh {
            self.refresh_current_page(g, menu);
        }
    }
}

// ---------------------------------------------------------------------------
// Mod Entry Point
// ---------------------------------------------------------------------------

fn register(m: &mut Mod) {
    let state = Rc::new(RefCell::new(StashState::default()));

    // Standardized Mod Menu button — auto-assigned non-conflicting F5–F12 by VIper Launcher.
    m.mod_menu(StashMenu {
        state: Rc::clone(&state),
        main_layout: Vec::new(),
        weapon_layout: Vec::new(),
    });

    // Quick shortcut (Alt+S, auto-seeded into mods/viper_passenger_seat_stash.toml on start).
    let st_quick = Rc::clone(&state);
    m.action("seat_stash_quick", Chord::new(Key::S).alt(), move |g| {
        action_quick_shortcut(g, &st_quick)
    });

    // Startup: seed TOML keybind and restore persisted settings/outfits.
    let st_start = Rc::clone(&state);
    m.on_start(move |g| {
        ensure_launcher_keybindings_seeded();
        st_start.borrow_mut().load_settings(g);
        ensure_watcher_running(g, &st_start);
        viper::log!(
            "passenger-seat-stash v{MOD_VERSION}: ready (Car Seat + Motorcycle/Bicycle Straps, Alt+S)"
        );
        Ok(())
    });

    // Unload cleanup: stop timer, invalidate in-flight applies, detach & remove any spawned props.
    let st_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        let (watcher, props) = {
            let mut st = st_unload.borrow_mut();
            st.apply_gen = st.apply_gen.wrapping_add(1);
            st.applying_outfit = false;
            let mut props = Vec::new();
            for s in st.stashes.values_mut() {
                props.extend(s.take_props());
            }
            st.stashes.clear();
            (st.watcher.take(), props)
        };
        if let Some(task) = watcher {
            g.cancel(task);
        }
        let mut attach = AttachNatives::default();
        for prop in props {
            detach_and_delete_prop(g, &mut attach, Some(prop));
        }
        viper::log!("passenger-seat-stash v{MOD_VERSION}: unloaded cleanly");
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// Host Unit Tests (`cargo test --lib --target aarch64-apple-darwin`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MemStore {
        strings: BTreeMap<String, String>,
        bools: BTreeMap<String, bool>,
        ints: BTreeMap<String, i64>,
    }

    impl StateStore for MemStore {
        fn get_str(&self, key: &str) -> Option<String> {
            self.strings.get(key).cloned()
        }
        fn get_bool(&self, key: &str) -> Option<bool> {
            self.bools.get(key).copied()
        }
        fn get_i64(&self, key: &str) -> Option<i64> {
            self.ints.get(key).copied()
        }
        fn set_str(&mut self, key: &str, value: &str) {
            self.strings.insert(String::from(key), String::from(value));
        }
        fn set_bool(&mut self, key: &str, value: bool) {
            self.bools.insert(String::from(key), value);
        }
        fn set_i64(&mut self, key: &str, value: i64) {
            self.ints.insert(String::from(key), value);
        }
        fn remove_key(&mut self, key: &str) {
            self.strings.remove(key);
            self.bools.remove(key);
            self.ints.remove(key);
        }
    }

    #[test]
    fn police_sighting_fires_only_for_visible_strapped_large_firearms() {
        // Nothing strapped (strapped_large_count == 0) -> NEVER triggers!
        assert_eq!(
            evaluate_police_sighting(true, 0, true, false, 1, true, true, 20_000, None),
            PoliceSightingAction::None
        );

        // Strapped rifle visible + alert officer in LOS (wanted 0 -> escalates to 1).
        assert_eq!(
            evaluate_police_sighting(true, 1, true, false, 0, true, true, 20_000, None),
            PoliceSightingAction::SpotAndEscalate { new_wanted_level: 1 }
        );

        // Strapped rifle visible + active heat (wanted 1 -> escalates to 2).
        assert_eq!(
            evaluate_police_sighting(true, 2, true, false, 1, true, false, 40_000, Some(20_000)),
            PoliceSightingAction::SpotAndEscalate { new_wanted_level: 2 }
        );

        // Inside cooldown (15s) -> does not spam.
        assert_eq!(
            evaluate_police_sighting(true, 1, true, false, 1, true, true, 25_000, Some(20_000)),
            PoliceSightingAction::None
        );

        // Feature toggled OFF -> never triggers.
        assert_eq!(
            evaluate_police_sighting(false, 2, true, false, 2, true, true, 50_000, None),
            PoliceSightingAction::None
        );

        // Player ignored by police (Never Wanted) -> never triggers.
        assert_eq!(
            evaluate_police_sighting(true, 1, true, true, 0, true, true, 50_000, None),
            PoliceSightingAction::None
        );
    }


    #[test]
    fn partner_boarding_is_blocked_while_stash_active_with_toast_cooldown() {
        assert_eq!(
            evaluate_partner_block(true, true, false, true, true, true, 10_000, None),
            PartnerBlockAction::CancelBoarding { notify: true }
        );
        assert_eq!(
            evaluate_partner_block(true, true, false, true, true, true, 12_000, Some(10_000)),
            PartnerBlockAction::CancelBoarding { notify: false }
        );
        assert_eq!(
            evaluate_partner_block(true, true, false, true, true, true, 15_000, Some(10_000)),
            PartnerBlockAction::CancelBoarding { notify: true }
        );
        assert_eq!(
            evaluate_partner_block(true, true, true, false, true, false, 20_000, None),
            PartnerBlockAction::EjectPassenger { notify: true }
        );
        assert_eq!(
            evaluate_partner_block(true, false, false, true, true, true, 25_000, None),
            PartnerBlockAction::None
        );
        assert_eq!(
            evaluate_partner_block(false, true, true, true, true, false, 25_000, None),
            PartnerBlockAction::None
        );
    }


    #[test]
    fn vehicle_filter_logic_matches_no_trunk_and_all_modes() {
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::NoTrunkOrTwoSeater, 0, 0),
            VehicleEligibility::NoPassengerSeat
        );
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::AllWithPassengerSeat, 0, 0),
            VehicleEligibility::NoPassengerSeat
        );
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::NoTrunkOrTwoSeater, 1, 4),
            VehicleEligibility::Eligible
        );
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::NoTrunkOrTwoSeater, 3, 2),
            VehicleEligibility::Eligible
        );
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::NoTrunkOrTwoSeater, 3, 6),
            VehicleEligibility::HasTrunkOrMultiSeat
        );
        assert_eq!(
            evaluate_vehicle_eligibility(VehicleMode::AllWithPassengerSeat, 3, 6),
            VehicleEligibility::Eligible
        );
    }


    #[test]
    fn body_hair_is_preserved_on_outfit_equip() {
        let mut body_hair_kinds = BTreeMap::new();
        body_hair_kinds.insert(0xAAAA_0001, 0x8C8F_5410);
        body_hair_kinds.insert(0xAAAA_0002, 0x7751_84B7);

        let cur = alloc::vec![
            Item { hash: 0x1111, variant: 0 },
            Item { hash: 0xAAAA_0001, variant: 3 },
            Item { hash: 0xAAAA_0002, variant: 1 },
        ];
        let target = alloc::vec![Item { hash: 0x2222, variant: 5 }];
        let merged = preserve_live_body_hair(&cur, &target, &body_hair_kinds);
        assert!(merged.contains(&Item { hash: 0x2222, variant: 5 }));
        assert!(merged.contains(&Item { hash: 0xAAAA_0001, variant: 3 }));
        assert!(merged.contains(&Item { hash: 0xAAAA_0002, variant: 1 }));
        assert!(!merged.contains(&Item { hash: 0x1111, variant: 0 }));
    }


    #[test]
    fn store_persists_settings_and_saved_outfits() {
        let mut store = MemStore::default();
        let mut state = StashState::default();
        state.vehicle_mode = VehicleMode::AllWithPassengerSeat;
        state.block_partner = false;
        state.police_spot_strapped = false;
        state.saved_outfits[0] = Some(StashedOutfit {
            name: String::from("Heist Suit"),
            model: JASON_MODEL,
            items: sample_items(7),
        });
        state.saved_outfits[2] = Some(StashedOutfit {
            name: String::from("Beach"),
            model: LUCIA_MODEL,
            items: sample_items(8),
        });
        state.save_to(&mut store);

        let mut restored = StashState::default();
        restored.load_from(&store);
        assert_eq!(restored.vehicle_mode, VehicleMode::AllWithPassengerSeat);
        assert!(!restored.block_partner);
        assert!(!restored.police_spot_strapped);
        assert_eq!(restored.saved_outfits.len(), MAX_SAVED_OUTFITS);
        let first = restored.saved_outfit(0).expect("slot #1 restored");
        assert_eq!(first.name, "Heist Suit");
        assert_eq!(first.model, JASON_MODEL);
        assert_eq!(first.items, sample_items(7));
        assert!(restored.saved_outfit(1).is_none());
        assert_eq!(restored.saved_outfit(2).map(|o| o.model), Some(LUCIA_MODEL));
    }


    #[test]
    fn toml_keybind_seeding_adds_default_without_overwriting_user_rebind() {
        let seeded = seed_missing_keybindings_toml("").expect("should seed missing key");
        assert!(seeded.contains("seat_stash_quick = \"Alt+S\""));
        assert_eq!(seed_missing_keybindings_toml(&seeded), None);
        let custom = "[keys]\nmenu = \"F8\"\nseat_stash_quick = \"Ctrl+K\"\n";
        assert_eq!(seed_missing_keybindings_toml(custom), None);
    }


    fn sample_items(tag: u32) -> Vec<Item> {
        alloc::vec![
            Item { hash: 0x1000 + tag, variant: 1 },
            Item { hash: 0x2000 + tag, variant: 2 },
        ]
    }

    fn weapon(tag: u32, size: WeaponSize) -> StashedWeapon {
        StashedWeapon {
            hash: 0xABCD_0000 + tag,
            ammo: 30 * tag,
            name: format!("Weapon #{tag}"),
            size,
            prop_model_hash: None,
            prop_obj: None,
        }
    }

    #[test]
    fn car_seat_holds_an_arsenal_and_gives_any_one_back() {
        let mut car = VehicleStash::new(VehicleCategory::Car);
        assert!(!car.is_active());
        assert_eq!(car.seat_status_text(true), "Occupied (Ped)");
        assert_eq!(
            car.stash_weapon_auto(true, weapon(1, WeaponSize::Large)),
            Err(StashError::SeatOccupied)
        );
        assert_eq!(
            car.stash_weapon_auto(false, weapon(1, WeaponSize::Large)),
            Ok(WeaponPlacement::CarSeat(0))
        );
        assert_eq!(
            car.stash_weapon_auto(false, weapon(2, WeaponSize::Small)),
            Ok(WeaponPlacement::CarSeat(1))
        );
        assert_eq!(car.seat_status_text(false), "Stash Active (2 guns)");
        // Tools that take no weapon slot are never stashed.
        assert_eq!(
            car.stash_weapon_auto(false, weapon(3, WeaponSize::Tool)),
            Err(StashError::NotAWeapon)
        );
        for i in 10..(10 + MAX_STASHED_WEAPONS as u32 - 2) {
            car.stash_weapon_auto(false, weapon(i, WeaponSize::Large)).unwrap();
        }
        assert_eq!(
            car.stash_weapon_auto(false, weapon(99, WeaponSize::Large)),
            Err(StashError::WeaponSlotsFull)
        );
        let gun = car.retrieve_weapon(1).unwrap();
        assert_eq!(gun.hash, 0xABCD_0002);
        assert_eq!(car.retrieve_weapon(500), Err(StashError::SlotEmpty));
        assert_eq!(car.visible_strapped_count(), 0);
    }

    #[test]
    fn motorcycle_has_no_box_only_two_straps_for_large_firearms() {
        let mut moto = VehicleStash::new(VehicleCategory::Motorcycle);
        // No storage box: pistols and tools are refused.
        assert_eq!(
            moto.stash_weapon_auto(false, weapon(1, WeaponSize::Small)),
            Err(StashError::SmallWeaponCannotStrap)
        );
        assert_eq!(
            moto.stash_weapon_auto(false, weapon(1, WeaponSize::Tool)),
            Err(StashError::NotAWeapon)
        );
        assert!(!moto.is_active());

        let mut w1 = weapon(1, WeaponSize::Large);
        w1.prop_obj = Some((0x1111, 1));
        let mut w2 = weapon(2, WeaponSize::Large);
        w2.prop_obj = Some((0x2222, 2));
        assert_eq!(moto.stash_weapon_auto(false, w1), Ok(WeaponPlacement::Strapped(0)));
        assert_eq!(moto.stash_weapon_auto(false, w2), Ok(WeaponPlacement::Strapped(1)));
        assert_eq!(
            moto.stash_weapon_auto(false, weapon(3, WeaponSize::Large)),
            Err(StashError::StrappedSlotsFull)
        );
        assert_eq!(moto.visible_strapped_count(), 2);

        // Taking the left one frees exactly the left side; the next rifle goes there.
        assert_eq!(moto.retrieve_strapped_weapon(0).unwrap().hash, 0xABCD_0001);
        assert_eq!(moto.retrieve_strapped_weapon(0), Err(StashError::SlotEmpty));
        assert_eq!(
            moto.stash_weapon_auto(false, weapon(4, WeaponSize::Large)),
            Ok(WeaponPlacement::Strapped(0))
        );

        let cleaned = moto.clean_up().expect("active moto cleans up");
        assert_eq!(cleaned.returned_weapons.len(), 2);
        assert_eq!(cleaned.removed_props, alloc::vec![(0x2222, 2)]);
        assert!(!moto.is_active());
        assert_eq!(moto.clean_up(), Err(StashError::AlreadyClean));
    }

    #[test]
    fn bicycle_frame_strap_holds_one_large_firearm() {
        let mut bike = VehicleStash::new(VehicleCategory::Bicycle);
        assert_eq!(VehicleCategory::Bicycle.max_outfits(), 0);
        assert_eq!(VehicleCategory::Motorcycle.max_outfits(), 0);
        assert_eq!(VehicleCategory::Car.max_outfits(), MAX_SAVED_OUTFITS);
        assert_eq!(
            bike.stash_weapon_auto(false, weapon(1, WeaponSize::Small)),
            Err(StashError::SmallWeaponCannotStrap)
        );
        assert_eq!(
            bike.stash_weapon_auto(false, weapon(1, WeaponSize::Large)),
            Ok(WeaponPlacement::Strapped(0))
        );
        assert_eq!(
            bike.stash_weapon_auto(false, weapon(2, WeaponSize::Large)),
            Err(StashError::StrappedSlotsFull)
        );
        assert_eq!(bike.seat_status_text(false), "Strapped 1/1 Large (Visible)");
        assert_eq!(bike.retrieve_strapped_weapon(1), Err(StashError::SlotEmpty));
        assert_eq!(bike.retrieve_strapped_weapon(0).unwrap().hash, 0xABCD_0001);
        assert!(!bike.is_active());
    }

    #[test]
    fn a_weapon_the_game_kept_is_taken_back_out_of_the_stash() {
        let mut car = VehicleStash::new(VehicleCategory::Car);
        car.stash_weapon_auto(false, weapon(1, WeaponSize::Large)).unwrap();
        car.stash_weapon_auto(false, weapon(2, WeaponSize::Large)).unwrap();
        assert_eq!(car.take_back(0xABCD_0002).map(|w| w.hash), Some(0xABCD_0002));
        assert_eq!(car.take_back(0xABCD_0002), None);
        assert_eq!(car.weapons.len(), 1);

        let mut moto = VehicleStash::new(VehicleCategory::Motorcycle);
        let mut w = weapon(7, WeaponSize::Large);
        w.prop_obj = Some((0x7777, 7));
        moto.stash_weapon_auto(false, w).unwrap();
        let back = moto.take_back(0xABCD_0007).expect("strapped copy");
        assert_eq!(back.prop_obj, Some((0x7777, 7)));
        assert!(!moto.is_active());
    }

    #[test]
    fn weapon_classification_uses_carry_kind_then_group() {
        // Handgun kind is the kind most pistols have.
        let entries = [("Pistol", Some(2)), ("Pistol", Some(2)), ("Rifle", Some(3)), ("", Some(0))];
        assert_eq!(handgun_kind_from(entries.iter().copied()), Some(2));
        assert_eq!(handgun_kind_from([("Rifle", Some(3))].iter().copied()), None);

        let hk = Some(2);
        // No weapon slot (binoculars, fishing rod, phone): a tool, whatever the group or name.
        assert_eq!(classify_weapon("", "Binoculars", Some(0), hk), WeaponSize::Tool);
        assert_eq!(classify_weapon("Heavy", "Fishing Rod", Some(7), hk), WeaponSize::Tool);
        // Long guns in their own slots are big.
        assert_eq!(classify_weapon("Rifle", "Carbine Rifle", Some(3), hk), WeaponSize::Large);
        assert_eq!(classify_weapon("Shotgun", "Pump Shotgun", Some(3), hk), WeaponSize::Large);
        assert_eq!(classify_weapon("Sniper", "Sniper Rifle", Some(1), hk), WeaponSize::Large);
        assert_eq!(classify_weapon("Heavy", "RPG", Some(1), hk), WeaponSize::Large);
        // A weapon sharing the pistols' slots is concealable, even an SMG.
        assert_eq!(classify_weapon("SMG", "Micro SMG", Some(2), hk), WeaponSize::Small);
        assert_eq!(classify_weapon("SMG", "Assault SMG", Some(3), hk), WeaponSize::Large);
        // Slotted but not a long gun: melee stays small.
        assert_eq!(classify_weapon("Melee", "Bat", Some(1), hk), WeaponSize::Small);
        // Unreadable carry kind: group and name decide, as in 0.2.2.
        assert_eq!(classify_weapon("Pistol", "Combat Pistol", None, hk), WeaponSize::Small);
        assert_eq!(classify_weapon("Rifle", "Carbine Rifle", None, None), WeaponSize::Large);
        assert_eq!(classify_weapon("", "Mystery", None, None), WeaponSize::Small);

        assert_eq!(classify_vehicle_category("BMX", 2, 0, 0), VehicleCategory::Bicycle);
        assert_eq!(classify_vehicle_category("Pegassi Bati 801", 2, 1, 0), VehicleCategory::Motorcycle);
        assert_eq!(classify_vehicle_category("Maibatsu Sanchez", 2, 1, 0), VehicleCategory::Motorcycle);
        assert_eq!(classify_vehicle_category("VCPD Police Cruiser", 4, 3, 6), VehicleCategory::Car);
    }

    #[test]
    fn wardrobe_only_on_foot_and_no_bag_or_box_rows_anywhere() {
        let on_foot = main_layout(None);
        assert!(on_foot.contains(&MainRow::Wardrobe));
        assert!(!on_foot.contains(&MainRow::ChangeOutfit));

        let car = main_layout(Some(VehicleCategory::Car));
        assert!(!car.contains(&MainRow::Wardrobe));
        assert!(car.contains(&MainRow::ChangeOutfit));
        assert!(car.contains(&MainRow::SeatWeapons));
        assert!(!car.contains(&MainRow::StrapInHand));

        for cat in [VehicleCategory::Motorcycle, VehicleCategory::Bicycle] {
            let l = main_layout(Some(cat));
            assert!(!l.contains(&MainRow::Wardrobe));
            assert!(!l.contains(&MainRow::ChangeOutfit));
            assert!(l.contains(&MainRow::StrapInHand));
            assert!(l.contains(&MainRow::Straps));
        }
    }
}
