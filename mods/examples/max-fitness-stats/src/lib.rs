//! Max Fitness Stats (`viper_max_fitness_stats` v0.2.1): 1-click Max All Fitness Stats,
//! individual Strength / Cardio / Health / Focus / Lung Capacity / Shooting / Stealth /
//! Flying / Driving sliders (0–100%), Phone Fitness App (0/4..4/4) stat sync, and
//! Infinite Focus / Special Ability lock.
//!
//! Default key (rebindable in VIper's Key Bindings tab or `mods/viper_max_fitness_stats.toml`):
//! - **F10**: Open the Max Fitness Stats menu
//!
//! Verified GTA VI (build 1.0.2.1) natives & engine addresses used:
//! - `ATTRIBUTE::GET_ATTRIBUTE_RANK` (`0xD6FBF21F5B371DC1`, RVA `0x04BF3BE0`)
//! - `ATTRIBUTE::SET_ATTRIBUTE_BASE_RANK` (`0xA2B82B1AA25ED1FD`, RVA `0x04BF8600`)
//! - `PLAYER::GET_PLAYER_INDEX` (`0x26A8372BB81C7A4F`, RVA `0x04501320`)
//! - `PLAYER::VI_GET_PLAYER_CHARACTER_HASH` (`0x6BB683FC651CCE47`, RVA `0x04500A90`)
//! - `_UNNAMED::_0x0CDE8ACB5D22736D` (`0x0CDE8ACB5D22736D`, RVA `0x045011F0`, char hash -> stat slot)
//! - `_UNNAMED::_0x5BEA2E0B99571F5A` (`0x5BEA2E0B99571F5A`, RVA `0x04BF3C60`, get character attribute points)
//! - `_UNNAMED::_0xC9441974E6FA0BD7` (`0xC9441974E6FA0BD7`, RVA `0x04BF8730`, set character attribute points)
//! - `PLAYER::VI_CHARGE_SPECIAL_ABILITY` (`0x8C63A2329E25363C`, RVA `0x044FCBF0`)
//! - `PLAYER::VI_FILL_PLAYER_SPECIAL_ABILITY_PART` (`0xFBAEC2554BC03245`, RVA `0x04505C50`)
//! - `PLAYER::VI_GET_PLAYER_SPECIAL_ABILITY_AMOUNT` (`0xCB46515410D66217`, RVA `0x04501440`)
//! - `PLAYER::IS_SPECIAL_ABILITY_ACTIVE` (`0x82569A0F4E9DDC34`, RVA `0x045038E0`)
//! - `PLAYER::IS_SPECIAL_ABILITY_ENABLED` (`0xA062B76B21937A68`, RVA `0x04503960`)
//! - `PLAYER::_SPECIAL_ABILITY_SET_DISABLED` (`0x10FE878A519C8447`, RVA `0x04509250`)
//! - `PED::_RESTORE_PED_STAMINA` (`0x76405DE098A97F2F`, RVA `0x04BD54C0`)
//! - `PED::_GET_PED_MAX_STAMINA` (`0x49EC11AA34BD501D`, RVA `0x04BCD340`)
//! - `PED::_SET_STAMINA_DEPLETION_MULTIPLIER` (`0x7A276DB410A5C2DD`, RVA `0x04BDB850`)
//! - `PED::_SET_STAMINA_RECHARGE_MULTIPLIER` (`0xC5754B5BCBA36066`, RVA `0x04BDB8B0`)
//! - `PED::SET_PED_MAX_TIME_UNDERWATER` (`0xD7261ADD945BD73A`, RVA `0x04BD9A50`)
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
const HASH_GET_ATTRIBUTE_RANK: u64 = 0xD6FB_F21F_5B37_1DC1;
const HASH_SET_ATTRIBUTE_BASE_RANK: u64 = 0xA2B8_2B1A_A25E_D1FD;
const HASH_GET_PLAYER_INDEX: u64 = 0x26A8_372B_B81C_7A4F;
const HASH_VI_GET_PLAYER_CHARACTER_HASH: u64 = 0x6BB6_83FC_651C_CE47;
const HASH_GET_CHAR_STAT_ID: u64 = 0x0CDE_8ACB_5D22_736D;
const HASH_GET_CHAR_ATTRIBUTE_POINTS: u64 = 0x5BEA_2E0B_9957_1F5A;
const HASH_SET_CHAR_ATTRIBUTE_POINTS: u64 = 0xC944_1974_E6FA_0BD7;

const HASH_VI_CHARGE_SPECIAL_ABILITY: u64 = 0x8C63_A232_9E25_363C;
const HASH_VI_FILL_SPECIAL_ABILITY_PART: u64 = 0xFBAE_C255_4BC0_3245;
const HASH_VI_GET_SPECIAL_ABILITY_AMOUNT: u64 = 0xCB46_5154_10D6_6217;
const HASH_IS_SPECIAL_ABILITY_ACTIVE: u64 = 0x8256_9A0F_4E9D_DC34;
const HASH_IS_SPECIAL_ABILITY_ENABLED: u64 = 0xA062_B76B_2193_7A68;
const HASH_SPECIAL_ABILITY_SET_DISABLED: u64 = 0x10FE_878A_519C_8447;

const HASH_RESTORE_PED_STAMINA: u64 = 0x7640_5DE0_98A9_7F2F;
const HASH_GET_PED_MAX_STAMINA: u64 = 0x49EC_11AA_34BD_501D;
const HASH_SET_STAMINA_DEPLETION_MULT: u64 = 0x7A27_6DB4_10A5_C2DD;
const HASH_SET_STAMINA_RECHARGE_MULT: u64 = 0xC575_4B5B_CBA3_6066;
const HASH_SET_MAX_TIME_UNDERWATER: u64 = 0xD726_1ADD_945B_D73A;

// Verified CStatsMgr RVAs in game_scarlett_master.exe (build 1.0.2.1).
const RVA_PARSE_STAT_ID: u32 = 0x00CA_35D0;
const RVA_STATS_SET_INT: u32 = 0x0332_F990;
const RVA_STATS_SET_FLOAT: u32 = 0x0332_F9D0;

// Verified Phone Fitness App CStatsMgr stat hashes in game_scarlett_master.exe (build 1.0.2.1):
// - Protagonist stat scopes (0x1427C2F78, 0x143316B09, 0x145730D66/0x145730DA1):
//   char hash 0x072B3FF4 -> scope 0x25350E5C; char hash 0xD058819F -> scope 0xB3634B85.
// - Per-protagonist fitness level stat (0x1410D5E10 -> 0x143316210, 0x142ACABB0):
//   Stat(base=0x29BF0DEE, item=MUSCLE/CARDIO/FOCUS/WEIGHT, scope=protag_scope).
// - Story-aggregate fitness stats (0x145730DCE/0x145730DEB):
//   Stat(base=0x53CCC733, item=MUSCLE/CARDIO, scope=0xD609028B).
const CHAR_HASH_PROTAG_B: u32 = 0xD058_819F;
const SCOPE_PROTAG_A: u32 = 0x2535_0E5C;
const SCOPE_PROTAG_B: u32 = 0xB363_4B85;
const SCOPE_STORY_AGG: u32 = 0xD609_028B;

const STAT_BASE_FITNESS_LEVEL: u32 = 0x29BF_0DEE;
const STAT_BASE_FITNESS_AGG: u32 = 0x53CC_C733;
const ITEM_MUSCLE: u32 = 0xBA36_579A; // joaat("MUSCLE")
const ITEM_CARDIO: u32 = 0x151F_A137; // joaat("CARDIO")
const ITEM_FOCUS: u32 = 0xE391_E9E5; // joaat("FOCUS")
const ITEM_WEIGHT: u32 = 0x9C0E_774C; // joaat("WEIGHT")

// Verified GTA VI 1.0.2.1 ePedAttribute enum (37 entries, 0..0x25, .rdata @ 0x146530D20,
// parEnumData @ 0x146D30BE8). Note: PA_MeleeStamina (2) shifted PA_SpecialAbility to 3,
// slots 4..8 are horse/animal attributes, and slots 24..35 hold the player's 0..100
// regen, muscle, max-capacity, and shooting skill bars.
const ATTR_HEALTH: i32 = 0; // PA_Health (max 25)
const ATTR_STAMINA: i32 = 1; // PA_Stamina (max 10)
const ATTR_MELEE_STAMINA: i32 = 2; // PA_MeleeStamina (max 25)
const ATTR_SPECIAL_ABILITY: i32 = 3; // PA_SpecialAbility (0..100)
const ATTR_STRENGTH: i32 = 19; // MTR_Strength (max 10)
const ATTR_GRIT: i32 = 20; // MTR_Grit (max 10)
const ATTR_HEALTH_REGEN: i32 = 24; // PA_HealthRegeneration (0..100)
const ATTR_STAMINA_REGEN: i32 = 25; // PA_StaminaRegeneration (0..100)
const ATTR_MELEE_STAMINA_REGEN: i32 = 26; // PA_MeleeStaminaRegeneration (0..100)
const ATTR_SPECIAL_ABILITY_REGEN: i32 = 27; // PA_SpecialAbilityRegeneration (0..100)
const ATTR_BODY_MUSCLE: i32 = 29; // SA_BodyMuscle (0..100; triggers MUSCLE hook 0x1457D4230)
const ATTR_HEALTH_MAX: i32 = 30; // PA_HealthMax (0..100)
const ATTR_STAMINA_MAX: i32 = 31; // PA_StaminaMax (0..100)
const ATTR_MELEE_STAMINA_MAX: i32 = 32; // PA_MeleeStaminaMax (0..100)
const ATTR_SPECIAL_ABILITY_MAX: i32 = 33; // PA_SpecialAbilityMax (0..100)
const ATTR_SHOOTING_SKILL: i32 = 35; // PA_ShootingSkill (0..100)

const PAGE_MAIN: u32 = 0;
const PAGE_STAT_SLIDER: u32 = 1;

const ROW_MAX_ALL: usize = 0;
const ROW_INF_FOCUS: usize = 1;
const ROW_INF_STAMINA: usize = 2;
const ROW_LOCK_STATS: usize = 3;
const ROW_STATS_START: usize = 4;

const SLIDER_STEPS: &[u8] = &[0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100];

#[derive(Clone, Copy, PartialEq, Eq)]
enum FitnessStat {
    Strength = 0,
    Cardio = 1,
    Health = 2,
    Focus = 3,
    LungCapacity = 4,
    Shooting = 5,
    Stealth = 6,
    Flying = 7,
    Driving = 8,
}

const ALL_STATS: [FitnessStat; 9] = [
    FitnessStat::Strength,
    FitnessStat::Cardio,
    FitnessStat::Health,
    FitnessStat::Focus,
    FitnessStat::LungCapacity,
    FitnessStat::Shooting,
    FitnessStat::Stealth,
    FitnessStat::Flying,
    FitnessStat::Driving,
];

impl FitnessStat {
    fn index(self) -> usize {
        self as usize
    }

    fn label(self) -> &'static str {
        match self {
            Self::Strength => "Strength / Muscle",
            Self::Cardio => "Cardio / Stamina",
            Self::Health => "Health / Vitality",
            Self::Focus => "Focus / Special Ability",
            Self::LungCapacity => "Lung Capacity",
            Self::Shooting => "Shooting",
            Self::Stealth => "Stealth",
            Self::Flying => "Flying",
            Self::Driving => "Driving",
        }
    }

    fn store_key(self) -> &'static str {
        match self {
            Self::Strength => "max_fitness.strength",
            Self::Cardio => "max_fitness.cardio",
            Self::Health => "max_fitness.health",
            Self::Focus => "max_fitness.focus",
            Self::LungCapacity => "max_fitness.lung",
            Self::Shooting => "max_fitness.shooting",
            Self::Stealth => "max_fitness.stealth",
            Self::Flying => "max_fitness.flying",
            Self::Driving => "max_fitness.driving",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Strength => "Boosts Body Muscle (#29), Melee Stamina Max/Regen (#32/#2/#26), and Strength (#19)",
            Self::Cardio => "Boosts Stamina Max/Regen (#31/#1/#25), sprint endurance, and recharge rate",
            Self::Health => "Boosts Health Max (#30), Health Rank (#0), and Health Regeneration (#24)",
            Self::Focus => "Boosts Special Ability Max (#33), Special Ability (#3), and Focus Regen (#27)",
            Self::LungCapacity => "Boosts underwater breath time (up to 1000s at 100%) and lung stat",
            Self::Shooting => "Boosts Shooting Skill (#35), Grit (#20), and weapon accuracy",
            Self::Stealth => "Boosts stealth skill stat across SP/story scopes",
            Self::Flying => "Boosts flying skill stat across SP/story scopes",
            Self::Driving => "Boosts driving skill stat across SP/story scopes",
        }
    }

    /// `(ePedAttribute id, max_scale)` pairs for this fitness category.
    /// `SET_CHAR_ATTR_POINTS` (`0xC9441974E6FA0BD7`) writes `char_data[attr]`, calls
    /// `SET_ATTRIBUTE_BASE_RANK` (which clamps to `[min_rank, max_rank]`), and broadcasts
    /// event `0x233` to update HUD/character menu bars.
    fn ped_attributes(self) -> &'static [(i32, i32)] {
        match self {
            Self::Strength => &[
                (ATTR_BODY_MUSCLE, 100),
                (ATTR_MELEE_STAMINA_MAX, 100),
                (ATTR_MELEE_STAMINA_REGEN, 100),
                (ATTR_MELEE_STAMINA, 25),
                (ATTR_STRENGTH, 10),
            ],
            Self::Cardio => &[
                (ATTR_STAMINA_MAX, 100),
                (ATTR_STAMINA_REGEN, 100),
                (ATTR_STAMINA, 10),
            ],
            Self::Health => &[
                (ATTR_HEALTH_MAX, 100),
                (ATTR_HEALTH_REGEN, 100),
                (ATTR_HEALTH, 25),
            ],
            Self::Focus => &[
                (ATTR_SPECIAL_ABILITY_MAX, 100),
                (ATTR_SPECIAL_ABILITY, 100),
                (ATTR_SPECIAL_ABILITY_REGEN, 100),
            ],
            Self::LungCapacity => &[],
            Self::Shooting => &[(ATTR_SHOOTING_SKILL, 100), (ATTR_GRIT, 10)],
            Self::Stealth => &[],
            Self::Flying => &[],
            Self::Driving => &[],
        }
    }

    /// Matching item hash for GTA VI's Phone Fitness App `Stat(0x29BF0DEE, item, protag_scope)`.
    fn phone_fitness_item(self) -> Option<u32> {
        match self {
            Self::Strength => Some(ITEM_MUSCLE),
            Self::Cardio => Some(ITEM_CARDIO),
            Self::Focus => Some(ITEM_FOCUS),
            _ => None,
        }
    }

    fn stat_base_names(self) -> &'static [&'static str] {
        match self {
            Self::Strength => &["STRENGTH", "MUSCLE", "SP0_STRENGTH", "SP1_STRENGTH", "STAT_STRENGTH"],
            Self::Cardio => &[
                "STAMINA",
                "CARDIO",
                "SP0_STAMINA",
                "SP1_STAMINA",
                "SP0_CARDIO",
                "SP1_CARDIO",
            ],
            Self::Health => &["HEALTH", "SP0_HEALTH", "SP1_HEALTH"],
            Self::Focus => &["FOCUS", "SPECIAL_ABILITY", "SP0_SPECIAL_ABILITY", "SP1_SPECIAL_ABILITY"],
            Self::LungCapacity => &[
                "LUNG_CAPACITY",
                "SP0_LUNG_CAPACITY",
                "SP1_LUNG_CAPACITY",
                "LUNG",
            ],
            Self::Shooting => &[
                "SHOOTING_ABILITY",
                "SHOOTING",
                "SP0_SHOOTING_ABILITY",
                "SP1_SHOOTING_ABILITY",
            ],
            Self::Stealth => &[
                "STEALTH_ABILITY",
                "STEALTH",
                "SP0_STEALTH_ABILITY",
                "SP1_STEALTH_ABILITY",
            ],
            Self::Flying => &[
                "FLYING_ABILITY",
                "FLYING",
                "SP0_FLYING_ABILITY",
                "SP1_FLYING_ABILITY",
            ],
            Self::Driving => &[
                "WHEELIE_ABILITY",
                "DRIVING_ABILITY",
                "DRIVING",
                "SP0_DRIVING_ABILITY",
                "SP1_DRIVING_ABILITY",
            ],
        }
    }
}

#[derive(Clone, Copy)]
enum StatValueKind {
    Int,
    Float,
}

struct MatchedStat {
    category: usize,
    stat: Stat,
    kind: StatValueKind,
}

struct Natives {
    resolved: bool,
    get_attr_rank: Option<usize>,
    set_attr_base_rank: Option<usize>,
    get_player_index: Option<usize>,
    get_player_char_hash: Option<usize>,
    get_char_stat_id: Option<usize>,
    get_char_attr_pts: Option<usize>,
    set_char_attr_pts: Option<usize>,
    charge_special: Option<usize>,
    fill_special_part: Option<usize>,
    get_special_amount: Option<usize>,
    is_special_active: Option<usize>,
    is_special_enabled: Option<usize>,
    set_special_disabled: Option<usize>,
    restore_stamina: Option<usize>,
    get_max_stamina: Option<usize>,
    set_depletion_mult: Option<usize>,
    set_recharge_mult: Option<usize>,
    set_max_underwater: Option<usize>,
}

impl Natives {
    const fn new() -> Self {
        Self {
            resolved: false,
            get_attr_rank: None,
            set_attr_base_rank: None,
            get_player_index: None,
            get_player_char_hash: None,
            get_char_stat_id: None,
            get_char_attr_pts: None,
            set_char_attr_pts: None,
            charge_special: None,
            fill_special_part: None,
            get_special_amount: None,
            is_special_active: None,
            is_special_enabled: None,
            set_special_disabled: None,
            restore_stamina: None,
            get_max_stamina: None,
            set_depletion_mult: None,
            set_recharge_mult: None,
            set_max_underwater: None,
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
        self.get_attr_rank = find(HASH_GET_ATTRIBUTE_RANK);
        self.set_attr_base_rank = find(HASH_SET_ATTRIBUTE_BASE_RANK);
        self.get_player_index = find(HASH_GET_PLAYER_INDEX);
        self.get_player_char_hash = find(HASH_VI_GET_PLAYER_CHARACTER_HASH);
        self.get_char_stat_id = find(HASH_GET_CHAR_STAT_ID);
        self.get_char_attr_pts = find(HASH_GET_CHAR_ATTRIBUTE_POINTS);
        self.set_char_attr_pts = find(HASH_SET_CHAR_ATTRIBUTE_POINTS);
        self.charge_special = find(HASH_VI_CHARGE_SPECIAL_ABILITY);
        self.fill_special_part = find(HASH_VI_FILL_SPECIAL_ABILITY_PART);
        self.get_special_amount = find(HASH_VI_GET_SPECIAL_ABILITY_AMOUNT);
        self.is_special_active = find(HASH_IS_SPECIAL_ABILITY_ACTIVE);
        self.is_special_enabled = find(HASH_IS_SPECIAL_ABILITY_ENABLED);
        self.set_special_disabled = find(HASH_SPECIAL_ABILITY_SET_DISABLED);
        self.restore_stamina = find(HASH_RESTORE_PED_STAMINA);
        self.get_max_stamina = find(HASH_GET_PED_MAX_STAMINA);
        self.set_depletion_mult = find(HASH_SET_STAMINA_DEPLETION_MULT);
        self.set_recharge_mult = find(HASH_SET_STAMINA_RECHARGE_MULT);
        self.set_max_underwater = find(HASH_SET_MAX_TIME_UNDERWATER);
    }

    fn set_attr_base_rank(&self, ped: Handle, attr: i32, rank: i32) {
        if let Some(h) = self.set_attr_base_rank {
            let mut a = Args::new();
            a.handle(ped).i32(attr).i32(rank);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn get_attr_rank(&self, ped: Handle, attr: i32) -> Option<i32> {
        let h = self.get_attr_rank?;
        let mut a = Args::new();
        a.handle(ped).i32(attr);
        Some(unsafe { raw::invoke(h, &a, 1) }.i32())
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

    fn set_char_attr_pts(&self, char_stat_id: i32, attr: i32, points: i32) {
        if let Some(h) = self.set_char_attr_pts {
            let mut a = Args::new();
            a.i32(char_stat_id).i32(attr).i32(points);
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

    fn get_special_amount(&self, ped: Handle, ability_type: i32) -> Option<f32> {
        let h = self.get_special_amount?;
        let mut a = Args::new();
        a.handle(ped).i32(ability_type);
        Some(unsafe { raw::invoke(h, &a, 1) }.f32())
    }

    fn set_special_disabled(&self, ped: Handle, ability_type: i32, disabled: bool) {
        if let Some(h) = self.set_special_disabled {
            let mut a = Args::new();
            a.handle(ped).i32(ability_type).bool(disabled);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }

    fn is_special_active(&self, ped: Handle, ability_type: i32) -> bool {
        let Some(h) = self.is_special_active else {
            return false;
        };
        let mut a = Args::new();
        a.handle(ped).i32(ability_type);
        unsafe { raw::invoke(h, &a, 1) }.bool()
    }

    fn is_special_enabled(&self, ped: Handle, ability_type: i32) -> bool {
        let Some(h) = self.is_special_enabled else {
            return false;
        };
        let mut a = Args::new();
        a.handle(ped).i32(ability_type);
        unsafe { raw::invoke(h, &a, 1) }.bool()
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

    fn set_max_underwater(&self, ped: Handle, seconds: f32) {
        if let Some(h) = self.set_max_underwater {
            let mut a = Args::new();
            a.handle(ped).f32(seconds);
            unsafe { raw::invoke(h, &a, 0) };
        }
    }
}

/// Maps `VI_GET_PLAYER_CHARACTER_HASH` to GTA VI's protagonist `CStatsMgr` scope
/// (verified at `0x1427C2F78`: `0xD058819F -> 0xB3634B85`, else `0x25350E5C`).
fn protag_stat_scope(char_info: Option<(u32, i32)>) -> u32 {
    match char_info {
        Some((CHAR_HASH_PROTAG_B, _)) => SCOPE_PROTAG_B,
        _ => SCOPE_PROTAG_A,
    }
}

/// Writes an int stat directly via `CStatsMgr` after verifying `Stat::exists(g)`.
fn write_stat_direct_i32(g: &Game<'_>, stat: Stat, val: i32) -> bool {
    if !stat.exists(g) {
        return false;
    }
    let raw_id: [u32; 4] = [stat.base, stat.item, stat.scope, u32::MAX];
    let mut parsed: [u32; 3] = [0; 3];
    // SAFETY: `parse_stat_id` (0x140CA35D0) and `CStatsMgr_SetInt` (0x14332F990)
    // verified in game_scarlett_master.exe; `stat.exists(g)` confirmed the stat is valid.
    unsafe {
        let parse_fn: extern "C" fn(*const [u32; 4], *mut [u32; 3]) =
            core::mem::transmute(game_addr(RVA_PARSE_STAT_ID));
        parse_fn(&raw_id, &mut parsed);

        let set_fn: extern "C" fn(*const [u32; 3], i32, u64) -> bool =
            core::mem::transmute(game_addr(RVA_STATS_SET_INT));
        set_fn(&parsed, val, 1)
    }
}

/// Writes an int or float stat directly via `CStatsMgr` after verifying `Stat::exists(g)`.
fn write_stat_direct(g: &Game<'_>, stat: Stat, kind: StatValueKind, pct: u8) -> bool {
    if !stat.exists(g) {
        return false;
    }
    let raw_id: [u32; 4] = [stat.base, stat.item, stat.scope, u32::MAX];
    let mut parsed: [u32; 3] = [0; 3];
    // SAFETY: `parse_stat_id` (0x140CA35D0) and `CStatsMgr_SetInt/Float` (0x14332F990/9D0)
    // verified in game_scarlett_master.exe; `stat.exists(g)` confirmed the stat is valid.
    unsafe {
        let parse_fn: extern "C" fn(*const [u32; 4], *mut [u32; 3]) =
            core::mem::transmute(game_addr(RVA_PARSE_STAT_ID));
        parse_fn(&raw_id, &mut parsed);

        match kind {
            StatValueKind::Int => {
                let set_fn: extern "C" fn(*const [u32; 3], i32, u64) -> bool =
                    core::mem::transmute(game_addr(RVA_STATS_SET_INT));
                set_fn(&parsed, pct as i32, 1)
            }
            StatValueKind::Float => {
                let set_fn: extern "C" fn(*const [u32; 3], f32, u64) -> bool =
                    core::mem::transmute(game_addr(RVA_STATS_SET_FLOAT));
                set_fn(&parsed, pct as f32, 1)
            }
        }
    }
}

fn slider_bar(pct: u8) -> String {
    let filled = (pct as usize + 5) / 10;
    let mut bar = String::with_capacity(18);
    bar.push('[');
    for i in 0..10 {
        bar.push(if i < filled { '|' } else { '.' });
    }
    bar.push_str(&format!("] {pct}%"));
    bar
}

struct State {
    /// Percentage (0..=100) for each of the 9 physical fitness stats.
    levels: [u8; 9],
    infinite_focus: bool,
    infinite_stamina: bool,
    lock_stats: bool,
    lock_tick_counter: u8,
    open_stat: FitnessStat,
    stats_probed: bool,
    matched_stats: Vec<MatchedStat>,
    natives: Natives,
}

impl State {
    fn new() -> Self {
        Self {
            levels: [100; 9],
            infinite_focus: false,
            infinite_stamina: false,
            lock_stats: false,
            lock_tick_counter: 0,
            open_stat: FitnessStat::Strength,
            stats_probed: false,
            matched_stats: Vec::new(),
            natives: Natives::new(),
        }
    }

    fn probe_stats(&mut self, g: &Game<'_>) {
        if self.stats_probed {
            return;
        }
        self.stats_probed = true;
        const SCOPES: &[&str] = &["", "STORY", "SP", "SP0", "SP1"];

        for stat_cat in ALL_STATS {
            for &base in stat_cat.stat_base_names() {
                for &scope in SCOPES {
                    let s = Stat::named(base, "", scope);
                    if s.exists(g) {
                        let kind = if s.float(g).is_some() {
                            StatValueKind::Float
                        } else {
                            StatValueKind::Int
                        };
                        viper::log!(
                            "max-fitness-stats: matched {} stat base={base} scope={scope}",
                            stat_cat.label()
                        );
                        self.matched_stats.push(MatchedStat {
                            category: stat_cat.index(),
                            stat: s,
                            kind,
                        });
                    }
                }
            }
        }
        viper::log!(
            "max-fitness-stats: stat probe complete ({} live stats matched)",
            self.matched_stats.len()
        );
    }

    fn apply_stat(&mut self, g: &Game<'_>, stat: FitnessStat, verbose_log: bool) {
        self.natives.ensure();
        self.probe_stats(g);
        let pct = self.levels[stat.index()].min(100);
        let char_info = self.natives.current_char_stat_id();

        if let Ok(me) = g.player() {
            if let Ok(ped_handle) = me.entity().handle() {
                for &(attr, max_scale) in stat.ped_attributes() {
                    // Scale 0..=100% into this attribute's true rank range (0..max_scale).
                    // At 100%, pass `max_scale` (or 100 for 0..100 attributes); SetAttributeBaseRank
                    // clamps cleanly to [min_rank, max_rank]. Importantly, `set_char_attr_pts`
                    // (0xC9441974E6FA0BD7 -> 0x145CD0D30) ALREADY updates char_data[attr], calls
                    // SetAttributeBaseRank(ped, attr, val), AND broadcasts UI event 0x233 —
                    // do NOT follow it with a 0..10 SetAttributeBaseRank call!
                    let target_val = ((pct as i32) * max_scale + 50) / 100;
                    let rank_before = if verbose_log {
                        self.natives.get_attr_rank(ped_handle, attr)
                    } else {
                        None
                    };
                    let pts_before = if verbose_log {
                        char_info.and_then(|(_, cid)| self.natives.get_char_attr_pts(cid, attr))
                    } else {
                        None
                    };

                    let already_matches = !verbose_log
                        && self.natives.get_attr_rank(ped_handle, attr) == Some(target_val);
                    if !already_matches {
                        if let Some((_, cid)) = char_info {
                            self.natives.set_char_attr_pts(cid, attr, target_val);
                        } else {
                            self.natives.set_attr_base_rank(ped_handle, attr, target_val);
                        }
                    }

                    if verbose_log {
                        let rank_after = self.natives.get_attr_rank(ped_handle, attr);
                        let pts_after =
                            char_info.and_then(|(_, cid)| self.natives.get_char_attr_pts(cid, attr));
                        viper::log!(
                            "max-fitness-stats: {} attr={} ({}% -> target={}): rank {:?}->{:?}, char_pts {:?}->{:?}",
                            stat.label(),
                            attr,
                            pct,
                            target_val,
                            rank_before,
                            rank_after,
                            pts_before,
                            pts_after
                        );
                    }
                }

                match stat {
                    FitnessStat::Cardio => {
                        let depl = (1.5 - (pct as f32 / 100.0) * 1.25).max(0.05);
                        let rech = 0.75 + (pct as f32 / 100.0) * 3.25;
                        if !self.infinite_stamina {
                            self.natives.set_stamina_depletion(ped_handle, depl);
                            self.natives.set_stamina_recharge(ped_handle, rech);
                        }
                        if pct >= 100 {
                            let max_s = self.natives.get_max_stamina(ped_handle).unwrap_or(100.0).max(100.0);
                            self.natives.restore_stamina(ped_handle, max_s);
                        }
                    }
                    FitnessStat::Health => {
                        if pct >= 100 {
                            if let Ok(max_hp) = me.max_health() {
                                let _ = me.set_health(max_hp);
                            }
                        }
                    }
                    FitnessStat::Focus => {
                        if pct >= 100 {
                            if verbose_log {
                                self.refill_focus(ped_handle);
                            } else {
                                self.top_up_focus_gentle(ped_handle);
                            }
                        }
                    }
                    FitnessStat::LungCapacity => {
                        // Scale underwater breath time from 10s (0%) up to 1000s (100%).
                        let secs = if pct >= 100 {
                            1000.0
                        } else {
                            10.0 + (pct as f32) * 3.0
                        };
                        self.natives.set_max_underwater(ped_handle, secs);
                    }
                    FitnessStat::Shooting => {
                        let _ = me.set_accuracy(pct as u32);
                    }
                    _ => {}
                }
            }
        }

        // Update GTA VI's Phone Fitness App stat `Stat(0x29BF0DEE, MUSCLE/CARDIO/FOCUS, protag_scope)`.
        if let Some(item_hash) = stat.phone_fitness_item() {
            let scope = protag_stat_scope(char_info);
            let phone_stat = Stat::new(STAT_BASE_FITNESS_LEVEL, item_hash, scope);
            if phone_stat.exists(g) {
                let before = phone_stat.int(g);
                // Phone Fitness App displays discrete 0/4..4/4 tiers; if live value is in 0..=4,
                // scale 0..=100% into 0..=4 (100% -> 4), otherwise write 0..=100 directly.
                let target = if before.unwrap_or(0) <= 4 {
                    (((pct as i32) * 4 + 50) / 100).clamp(0, 4)
                } else {
                    pct as i32
                };
                let ok = write_stat_direct_i32(g, phone_stat, target);
                if verbose_log {
                    let after = phone_stat.int(g);
                    viper::log!(
                        "max-fitness-stats: phone_fitness {} Stat(0x{:08X}, 0x{:08X}, 0x{:08X}) {:?} -> target={} (ok={}) -> {:?}",
                        stat.label(),
                        STAT_BASE_FITNESS_LEVEL,
                        item_hash,
                        scope,
                        before,
                        target,
                        ok,
                        after
                    );
                }
            } else if verbose_log {
                viper::log!(
                    "max-fitness-stats: phone_fitness {} Stat(0x{:08X}, 0x{:08X}, 0x{:08X}) not registered",
                    stat.label(),
                    STAT_BASE_FITNESS_LEVEL,
                    item_hash,
                    scope
                );
            }
        }

        let cat_idx = stat.index();
        for ms in &self.matched_stats {
            if ms.category == cat_idx {
                let _ = write_stat_direct(g, ms.stat, ms.kind, pct);
            }
        }
    }

    fn apply_all_stats(&mut self, g: &Game<'_>, verbose_log: bool) {
        for stat in ALL_STATS {
            self.apply_stat(g, stat, verbose_log);
        }
    }

    fn max_all(&mut self, g: &Game<'_>) {
        self.levels = [100; 9];
        self.apply_all_stats(g, true);
        let char_info = self.natives.current_char_stat_id();
        if let Ok(me) = g.player() {
            if let Ok(ped_handle) = me.entity().handle() {
                self.refill_focus(ped_handle);

                // Diagnostic snapshot of all non-zero ePedAttribute slots (0..37)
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
                viper::log!(
                    "max-fitness-stats: max_all complete (char={:?}) active attributes: [{summary}]",
                    char_info
                );

                // Diagnostic snapshot of Phone Fitness App stats (0x29BF0DEE) & story aggregates (0x53CCC733)
                let scope = protag_stat_scope(char_info);
                let s_m = Stat::new(STAT_BASE_FITNESS_LEVEL, ITEM_MUSCLE, scope).int(g);
                let s_c = Stat::new(STAT_BASE_FITNESS_LEVEL, ITEM_CARDIO, scope).int(g);
                let s_f = Stat::new(STAT_BASE_FITNESS_LEVEL, ITEM_FOCUS, scope).int(g);
                let s_w = Stat::new(STAT_BASE_FITNESS_LEVEL, ITEM_WEIGHT, scope).int(g);
                let agg_m = Stat::new(STAT_BASE_FITNESS_AGG, ITEM_MUSCLE, SCOPE_STORY_AGG).int(g);
                let agg_c = Stat::new(STAT_BASE_FITNESS_AGG, ITEM_CARDIO, SCOPE_STORY_AGG).int(g);
                viper::log!(
                    "max-fitness-stats: phone_fitness snapshot (scope=0x{:08X}): MUSCLE={:?} CARDIO={:?} FOCUS={:?} WEIGHT={:?} | agg MUSCLE={:?} CARDIO={:?}",
                    scope, s_m, s_c, s_f, s_w, agg_m, agg_c
                );
            }
        }
        self.save(g);
    }

    fn refill_focus(&self, ped_handle: Handle) {
        // Fill special ability / focus meter for both primary (0) and secondary (1) slots.
        for ability_type in 0..=1 {
            self.natives.set_special_disabled(ped_handle, ability_type, false);
            for part in 0..=2 {
                self.natives.fill_special_part(ped_handle, ability_type, part);
            }
            self.natives.charge_special(ped_handle, ability_type, 100.0);
        }
    }

    /// Gentle periodic focus top-up used during background ticks. Only calls
    /// `SPECIAL_ABILITY_CHARGE_ABSOLUTE` (omits `set_special_disabled` / `fill_special_part`,
    /// which reset/cancel active Focus when the player clicks both sticks).
    fn top_up_focus_gentle(&self, ped_handle: Handle) {
        for ability_type in 0..=1 {
            self.natives.charge_special(ped_handle, ability_type, 100.0);
        }
    }

    fn tick(&mut self, g: &Game<'_>) {
        if !self.infinite_focus && !self.infinite_stamina && !self.lock_stats {
            return;
        }
        self.natives.ensure();
        let Ok(me) = g.player() else { return };
        let Ok(ped_handle) = me.entity().handle() else { return };

        if self.infinite_focus {
            self.top_up_focus_gentle(ped_handle);
        }

        if self.infinite_stamina {
            let _ = me.set_infinite_stamina(true);
            self.natives.set_stamina_depletion(ped_handle, 0.0);
            self.natives.set_stamina_recharge(ped_handle, 10.0);
            let max_s = self.natives.get_max_stamina(ped_handle).unwrap_or(100.0).max(100.0);
            self.natives.restore_stamina(ped_handle, max_s);
        }

        if self.lock_stats {
            self.lock_tick_counter = self.lock_tick_counter.wrapping_add(1);
            if self.lock_tick_counter % 15 == 1 {
                self.apply_all_stats(g, false);
            }
        }
    }

    fn restore_on_unload(&mut self, g: &Game<'_>) {
        self.natives.ensure();
        if let Ok(me) = g.player() {
            let _ = me.set_infinite_stamina(false);
            if let Ok(ped_handle) = me.entity().handle() {
                self.natives.set_stamina_depletion(ped_handle, 1.0);
                self.natives.set_stamina_recharge(ped_handle, 1.0);
                self.natives.set_max_underwater(ped_handle, 30.0);
            }
        }
    }

    fn save(&self, g: &Game<'_>) {
        let store = g.store();
        for s in ALL_STATS {
            let _ = store.set(s.store_key(), self.levels[s.index()] as i64);
        }
        let _ = store.set("max_fitness.infinite_focus", self.infinite_focus);
        let _ = store.set("max_fitness.infinite_stamina", self.infinite_stamina);
        let _ = store.set("max_fitness.lock_stats", self.lock_stats);
    }

    fn load(&mut self, g: &Game<'_>) {
        let store = g.store();
        for s in ALL_STATS {
            if let Some(v) = store.get_i64(s.store_key()) {
                self.levels[s.index()] = v.clamp(0, 100) as u8;
            }
        }
        self.infinite_focus = store.get_bool("max_fitness.infinite_focus").unwrap_or(false);
        self.infinite_stamina = store.get_bool("max_fitness.infinite_stamina").unwrap_or(false);
        self.lock_stats = store.get_bool("max_fitness.lock_stats").unwrap_or(false);
    }
}

struct FitnessMenu {
    state: Rc<RefCell<State>>,
}

impl FitnessMenu {
    fn build_main(&self, g: &Game<'_>) -> Page {
        let mut st = self.state.borrow_mut();
        st.natives.ensure();

        let focus_detail = g
            .player()
            .ok()
            .and_then(|p| p.entity().handle().ok())
            .and_then(|h| {
                let amt = st.natives.get_special_amount(h, 0)?;
                let act = if st.natives.is_special_active(h, 0) {
                    " ACT"
                } else if st.natives.is_special_enabled(h, 0) {
                    ""
                } else {
                    ""
                };
                Some(format!("{:.0}%{act}", (amt * 100.0).clamp(0.0, 100.0)))
            })
            .unwrap_or_else(|| format!("--"));

        let mut rows: Vec<Row> = Vec::with_capacity(ROW_STATS_START + ALL_STATS.len());
        rows.push(
            Row::action("Max All Fitness Stats (1-Click)")
                .detail("100%")
                .description("Sets all 9 physical/fitness stats, ped max-capacity attributes, and Focus meter to 100%"),
        );
        rows.push(
            Row::toggle("Infinite Focus / Special Ability", st.infinite_focus)
                .detail(focus_detail)
                .description("Continuously fills and unlocks Special Ability / Focus meter"),
        );
        rows.push(
            Row::toggle("Infinite Stamina (Zero Depletion)", st.infinite_stamina)
                .description("Disables stamina drain and sets recharge multiplier to 10.0x"),
        );
        rows.push(
            Row::toggle("Keep Custom Stat Levels Locked", st.lock_stats)
                .description("Continuously re-applies your chosen slider values every second"),
        );

        for s in ALL_STATS {
            let pct = st.levels[s.index()];
            rows.push(
                Row::submenu(s.label())
                    .detail(slider_bar(pct))
                    .description(s.description()),
            );
        }

        Page::new(PAGE_MAIN, "Max Fitness Stats", rows)
    }

    fn build_slider_page(&self, g: &Game<'_>, stat: FitnessStat) -> Page {
        let mut st = self.state.borrow_mut();
        st.open_stat = stat;
        let cur = st.levels[stat.index()];
        let live_rank = g
            .player()
            .ok()
            .and_then(|p| p.entity().handle().ok())
            .and_then(|h| stat.ped_attributes().first().and_then(|&(a, _)| st.natives.get_attr_rank(h, a)));
        let live_pts = st.natives.current_char_stat_id().and_then(|(_, cid)| {
            stat.ped_attributes()
                .first()
                .and_then(|&(a, _)| st.natives.get_char_attr_pts(cid, a))
        });

        let title = match (live_rank, live_pts) {
            (Some(r), Some(p)) => format!("{} ({cur}% | Rank {r} | Pts {p})", stat.label()),
            (Some(r), None) => format!("{} ({cur}% | Rank {r})", stat.label()),
            (None, Some(p)) => format!("{} ({cur}% | Pts {p})", stat.label()),
            (None, None) => format!("{} ({cur}%)", stat.label()),
        };

        let rows: Vec<Row> = SLIDER_STEPS
            .iter()
            .map(|&pct| {
                let badge = if pct == cur { "selected" } else { "" };
                Row::action(format!("{pct}%  {}", slider_bar(pct)))
                    .detail(badge)
                    .description(stat.description())
            })
            .collect();

        let mut page = Page::new(PAGE_STAT_SLIDER, title, rows);
        let idx = SLIDER_STEPS
            .iter()
            .position(|&p| p == cur)
            .unwrap_or(SLIDER_STEPS.len() - 1);
        page.select(idx);
        page
    }

    fn refresh_main(&self, g: &Game<'_>, menu: &mut Menu) {
        let page = self.build_main(g);
        if let Some(p) = menu.page_mut() {
            p.title = page.title;
            p.set_rows(page.rows);
        }
    }
}

impl MenuHandler for FitnessMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_main(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_MAX_ALL,
            } => {
                self.state.borrow_mut().max_all(g);
                let _ = g.notify("All Fitness Stats & Focus maxed to 100%!");
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_INF_FOCUS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.infinite_focus = on;
                    st.save(g);
                    if on {
                        st.natives.ensure();
                        if let Ok(me) = g.player() {
                            if let Ok(h) = me.entity().handle() {
                                st.refill_focus(h);
                            }
                        }
                    }
                }
                let _ = g.notify(if on {
                    "Infinite Focus / Special Ability: ON"
                } else {
                    "Infinite Focus / Special Ability: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_INF_STAMINA,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.infinite_stamina = on;
                    st.save(g);
                    if !on {
                        if let Ok(me) = g.player() {
                            let _ = me.set_infinite_stamina(false);
                            if let Ok(h) = me.entity().handle() {
                                st.natives.set_stamina_depletion(h, 1.0);
                                st.natives.set_stamina_recharge(h, 1.0);
                            }
                        }
                    } else {
                        st.tick(g);
                    }
                }
                let _ = g.notify(if on {
                    "Infinite Stamina: ON"
                } else {
                    "Infinite Stamina: OFF"
                });
                self.refresh_main(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_LOCK_STATS,
                on,
            } => {
                {
                    let mut st = self.state.borrow_mut();
                    st.lock_stats = on;
                    st.save(g);
                    if on {
                        st.apply_all_stats(g, true);
                    }
                }
                self.refresh_main(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row,
            } if row >= ROW_STATS_START => {
                let idx = row - ROW_STATS_START;
                if let Some(&stat) = ALL_STATS.get(idx) {
                    menu.push(self.build_slider_page(g, stat));
                }
            }
            Event::Selected {
                page: PAGE_STAT_SLIDER,
                row,
            } => {
                if let Some(&pct) = SLIDER_STEPS.get(row) {
                    let stat = {
                        let mut st = self.state.borrow_mut();
                        let s = st.open_stat;
                        st.levels[s.index()] = pct;
                        st.apply_stat(g, s, true);
                        st.save(g);
                        s
                    };
                    let _ = g.notify(&format!("{}: {}%", stat.label(), pct));
                    let refreshed = self.build_slider_page(g, stat);
                    if let Some(p) = menu.page_mut() {
                        p.title = refreshed.title;
                        p.set_rows(refreshed.rows);
                    }
                }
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
            viper::log!("max-fitness-stats v0.2.1 ready");
            if st.lock_stats {
                st.apply_all_stats(g, false);
            }
        }
        let s_tick = Rc::clone(&s_start);
        g.every(200, move |g| {
            s_tick.borrow_mut().tick(g);
            Ok(Flow::Continue)
        });
        Ok(())
    });

    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        s_unload.borrow_mut().restore_on_unload(g);
        Ok(())
    });

    let s_max = Rc::clone(&state);
    m.unbound_action("max_all_fitness_stats", move |g| {
        s_max.borrow_mut().max_all(g);
        let _ = g.notify("All Fitness Stats & Focus maxed to 100%!");
        Ok(())
    });

    let s_focus = Rc::clone(&state);
    m.unbound_action("toggle_infinite_focus", move |g| {
        let on = {
            let mut st = s_focus.borrow_mut();
            st.infinite_focus = !st.infinite_focus;
            st.save(g);
            st.infinite_focus
        };
        let _ = g.notify(if on {
            "Infinite Focus / Special Ability: ON"
        } else {
            "Infinite Focus / Special Ability: OFF"
        });
        Ok(())
    });

    let s_menu = Rc::clone(&state);
    m.menu(Key::F10, FitnessMenu { state: s_menu });
}
