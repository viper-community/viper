//! Partner Slap (`viper_partner_slap` v0.1.0) for GTA VI (VIper).
//!
//! A lighthearted, PG-13 Jason <-> Lucia couple interaction mod:
//! - **Mutual Partner Detection**: Works when Jason is near Lucia OR Lucia is near Jason
//!   (and seamlessly supports Appearance Menu / Character Swap via GTA VI's secondary
//!   player ped native `0xDA47_D31E_9BE2_9968` with nearby protagonist model fallback).
//! - **Playful Slap & Reactions**: Trigger via **Alt+G** (auto-seeded into
//!   `mods/viper_partner_slap.toml` under `[keys]` for VIper Launcher → Key Bindings) or
//!   from the in-game menu (`Partner Slap v0.1.0`). Plays a smooth right-arm slap/pat
//!   gesture on the player, partner reaction (laugh/smirk nod on good terms, annoyed
//!   head-shake & optional playful slap-back on bad terms), direct RAGE9 `crSkeleton` +
//!   `FacialController` expressions, and tactile frontend audio. Never deals lethal damage
//!   and always keeps the partner friendly.
//! - **Persisted Relationship System (`0–100`, default `70`)**: Saved via `g.store()` across
//!   sessions, with live tension tracking if the player recently aimed at, fired near, or
//!   bumped/injured their partner.

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::audio;
use viper::commands::Args;
use viper::controls;
use viper::facial::{
    quat_from_euler, quat_mul, quat_normalize, FacialController, FacialPreset, SkeletonBufferView,
};
use viper::glb::bones as skel_bones;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::native_mesh;
use viper::{
    Chord, DeathState, Flow, Game, Key, Mod, Model, Ped, Relationship, RelationshipGroup, Result,
    TaskId, TaskKind, Vec3,
};
use viper_rt::config::Config;
#[cfg(not(test))]
use viper_rt::sys;

viper::register!(register);

// ---------------------------------------------------------------------------
// Verified GTA VI 1.0.2.1 constants & natives
// ---------------------------------------------------------------------------

/// Verified protagonist model hashes (`player_story000_01` = Jason, `player_story000_00` = Lucia).
const JASON_MODEL: Model = Model::from_hash(0xFBF1_DAE4_1545_B75D);
const LUCIA_MODEL: Model = Model::from_hash(0x6B13_B6B4_3F95_9856);

/// Verified GTA VI 1.0.2.1 native hash for the secondary protagonist ped handle.
const NATIVE_VI_GET_SECONDARY_PLAYER_PED: u64 = 0xDA47_D31E_9BE2_9968;

/// Verified GTA VI 1.0.2.1 frontend HUD sound set and sounds (same as `outfit-editor` / `spotify-radio`).
const MENU_SOUNDS: u32 = 0xC39B_8368;
const SOUND_OK: u32 = 0x2290_93E8;
const SOUND_NO: u32 = 0x9437_2832;

/// Default hotkey seeded into `mods/viper_partner_slap.toml` under `[keys]`.
const DEFAULT_KEY_SLAP_PARTNER: &str = "Alt+G";

/// Cooldown between slaps in milliseconds (3 seconds).
const SLAP_COOLDOWN_MS: u64 = 3_000;

/// Tension duration after hostile/reckless actions near partner (30 seconds).
const TENSION_HOSTILE_MS: u64 = 30_000;

/// Extra tension duration after a bad-terms slap (15 seconds).
const TENSION_BAD_SLAP_MS: u64 = 15_000;

/// Minimum interval between tension penalties from the background watcher (5 seconds).
const TENSION_THROTTLE_MS: u64 = 5_000;

/// Relationship bounds and scoring deltas.
const RELATIONSHIP_DEFAULT: i32 = 70;
const RELATIONSHIP_MIN: i32 = 0;
const RELATIONSHIP_MAX: i32 = 100;
const GOOD_TERMS_THRESHOLD: i32 = 50;
const GOOD_TERMS_DELTA: i32 = 3;
const BAD_TERMS_DELTA: i32 = -5;

/// Configurable interaction range presets in meters (default index 1 = 2.5m).
const RANGE_PRESETS: [f32; 3] = [2.0, 2.5, 3.5];
const DEFAULT_RANGE_IDX: usize = 1;

/// Store keys (`g.store()`).
const STORE_RELATIONSHIP: &str = "relationship";
const STORE_MUTUAL_MODE: &str = "mutual_mode";
const STORE_SLAP_BACK: &str = "slap_back";
const STORE_RANGE_IDX: &str = "range_idx";

// Menu page & row IDs.
const PAGE_MAIN: u32 = 0;
const PAGE_RELATIONSHIP: u32 = 1;

const ROW_SLAP_NOW: usize = 0;
const ROW_RELATIONSHIP: usize = 1;
const ROW_MUTUAL_MODE: usize = 2;
const ROW_SLAP_BACK: usize = 3;
const ROW_RANGE: usize = 4;

const REL_ROW_PLUS_5: usize = 0;
const REL_ROW_MINUS_5: usize = 1;
const REL_ROW_SET_GOOD: usize = 2;
const REL_ROW_SET_TENSE: usize = 3;
const REL_ROW_CLEAR_TENSION: usize = 4;

// ---------------------------------------------------------------------------
// Pure testable domain logic (relationship, cooldown, mutual gating, TOML seeding)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartnerRole {
    Jason,
    Lucia,
    Partner,
}

impl PartnerRole {
    fn display_name(self) -> &'static str {
        match self {
            Self::Jason => "Jason",
            Self::Lucia => "Lucia",
            Self::Partner => "Partner",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlapOutcome {
    GoodTerms { delta: i32, new_level: i32 },
    BadTerms { delta: i32, new_level: i32 },
}

impl SlapOutcome {
    fn is_good(self) -> bool {
        matches!(self, Self::GoodTerms { .. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RelationshipState {
    level: i32,
    tension_until_ms: u64,
    last_tension_penalty_ms: u64,
}

impl Default for RelationshipState {
    fn default() -> Self {
        Self::new(RELATIONSHIP_DEFAULT)
    }
}

impl RelationshipState {
    fn new(level: i32) -> Self {
        Self {
            level: level.clamp(RELATIONSHIP_MIN, RELATIONSHIP_MAX),
            tension_until_ms: 0,
            last_tension_penalty_ms: 0,
        }
    }

    fn is_recently_hostile(&self, now_ms: u64) -> bool {
        now_ms < self.tension_until_ms
    }

    fn is_good_terms(&self, now_ms: u64) -> bool {
        self.level >= GOOD_TERMS_THRESHOLD && !self.is_recently_hostile(now_ms)
    }

    fn status_label(&self, now_ms: u64) -> &'static str {
        if self.is_recently_hostile(now_ms) {
            "Tense (Recent Hostility)"
        } else if self.level >= GOOD_TERMS_THRESHOLD {
            "Good Terms"
        } else {
            "Tense"
        }
    }

    fn adjust(&mut self, delta: i32) -> i32 {
        self.level = (self.level + delta).clamp(RELATIONSHIP_MIN, RELATIONSHIP_MAX);
        self.level
    }

    fn set_level(&mut self, value: i32) -> i32 {
        self.level = value.clamp(RELATIONSHIP_MIN, RELATIONSHIP_MAX);
        self.level
    }

    fn clear_tension(&mut self) {
        self.tension_until_ms = 0;
    }

    /// Records a hostile/reckless event near the partner (aiming, shooting near, or hurting them).
    /// Returns `true` if a relationship penalty was applied (throttled to avoid spamming).
    fn record_hostility(&mut self, now_ms: u64, penalty: i32) -> bool {
        let until = now_ms.saturating_add(TENSION_HOSTILE_MS);
        if until > self.tension_until_ms {
            self.tension_until_ms = until;
        }
        if self.last_tension_penalty_ms == 0
            || now_ms.saturating_sub(self.last_tension_penalty_ms) >= TENSION_THROTTLE_MS
        {
            self.last_tension_penalty_ms = now_ms;
            if penalty > 0 {
                self.adjust(-penalty);
            }
            return true;
        }
        false
    }

    /// Applies one playful slap at `now_ms`, updating relationship level and tension.
    fn apply_slap(&mut self, now_ms: u64) -> SlapOutcome {
        if self.is_good_terms(now_ms) {
            let new_level = self.adjust(GOOD_TERMS_DELTA);
            SlapOutcome::GoodTerms {
                delta: GOOD_TERMS_DELTA,
                new_level,
            }
        } else {
            let new_level = self.adjust(BAD_TERMS_DELTA);
            let until = now_ms.saturating_add(TENSION_BAD_SLAP_MS);
            if until > self.tension_until_ms {
                self.tension_until_ms = until;
            }
            SlapOutcome::BadTerms {
                delta: BAD_TERMS_DELTA,
                new_level,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CooldownState {
    last_trigger_ms: Option<u64>,
}

impl CooldownState {
    fn remaining_ms(&self, now_ms: u64, cooldown_ms: u64) -> u64 {
        match self.last_trigger_ms {
            Some(last) => cooldown_ms.saturating_sub(now_ms.saturating_sub(last)),
            None => 0,
        }
    }

    fn try_trigger(&mut self, now_ms: u64, cooldown_ms: u64) -> core::result::Result<(), u64> {
        let rem = self.remaining_ms(now_ms, cooldown_ms);
        if rem > 0 {
            return Err(rem);
        }
        self.last_trigger_ms = Some(now_ms);
        Ok(())
    }
}

/// Checks whether the current player/partner pairing is permitted under `mutual_mode`.
/// When `mutual_mode` is `false`, only Jason -> Lucia (or swapped player -> Lucia) is enabled.
fn is_pair_allowed(player_role: Option<PartnerRole>, partner_role: PartnerRole, mutual_mode: bool) -> bool {
    if mutual_mode {
        return true;
    }
    match (player_role, partner_role) {
        (Some(PartnerRole::Lucia), _) => false,
        (_, PartnerRole::Jason) => false,
        _ => true,
    }
}

/// Builds a lighthearted PG-13 toast message for the slap outcome.
fn format_slap_toast(
    partner_role: PartnerRole,
    outcome: SlapOutcome,
    slap_back_enabled: bool,
    flavor_idx: usize,
) -> String {
    let who = partner_role.display_name();
    match outcome {
        SlapOutcome::GoodTerms { delta, new_level } => {
            let verb = match (partner_role, flavor_idx % 3) {
                (PartnerRole::Lucia, 0) => "laughed!",
                (PartnerRole::Lucia, 1) => "smirked and winked!",
                (PartnerRole::Lucia, _) => "loved the attention!",
                (PartnerRole::Jason, 0) => "smirked!",
                (PartnerRole::Jason, 1) => "chuckled!",
                (PartnerRole::Jason, _) => "grinned back!",
                (PartnerRole::Partner, 0) => "laughed!",
                (PartnerRole::Partner, 1) => "smirked!",
                (PartnerRole::Partner, _) => "grinned back!",
            };
            format!("{who} {verb} Relationship: {new_level}/100 (+{delta})")
        }
        SlapOutcome::BadTerms { delta, new_level } => {
            let verb = if slap_back_enabled {
                match flavor_idx % 2 {
                    0 => "wasn't having it and slapped back!",
                    _ => "swatted your hand away!",
                }
            } else {
                match flavor_idx % 2 {
                    0 => "wasn't having it!",
                    _ => "gave you a cold glare!",
                }
            };
            format!("{who} {verb} Relationship: {new_level}/100 ({delta})")
        }
    }
}

// ---------------------------------------------------------------------------
// VIper Launcher Key Bindings TOML seeding (`mods/viper_partner_slap.toml`)
// ---------------------------------------------------------------------------

/// Seeds missing `[keys]` entries (`slap_partner = "Alt+G"`) into `mods/viper_partner_slap.toml`
/// so VIper Launcher's Key Bindings tab displays and lets users rebind `slap_partner` alongside
/// `menu`. Never overwrites existing user bindings or `[mod]` settings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;
    if cfg.get("keys.slap_partner").is_none() {
        cfg.set("keys.slap_partner", DEFAULT_KEY_SLAP_PARTNER);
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
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_partner_slap.toml");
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
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_partner_slap.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// ---------------------------------------------------------------------------
// Direct RAGE9 crSkeleton & FacialController playful animation playback
// ---------------------------------------------------------------------------

/// Fractional part of a non-negative `f32` in `[0.0, 1.0)` without invoking `fmodf` in `no_std`.
fn frac01(x: f32) -> f32 {
    let clamped = if x < 0.0 { 0.0 } else { x };
    clamped - (clamped as i32 as f32)
}

/// Smooth bell-curve envelope `0 -> 1 -> 0` over `[0.0, 1.0]`.
fn smooth_pulse(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    // 4 * c * (1 - c) smoothed: gentle wind-up, crisp peak at 0.5, smooth return.
    let s = 4.0 * c * (1.0 - c);
    s * s * (3.0 - 2.0 * s)
}

/// Applies an additive local Euler rotation (radians) to one bone by JOAAT hash, returning its index.
fn add_bone_euler(
    view: &mut SkeletonBufferView,
    skel: usize,
    bone_id: u32,
    pitch: f32,
    yaw: f32,
    roll: f32,
) -> Option<usize> {
    let idx = native_mesh::skeleton_bone_index(skel, bone_id)?;
    if idx < 0 {
        return None;
    }
    let bone_idx = idx as usize;
    let slot = view.bone_to_slot(bone_idx)?;
    let mut local = view.read_local(slot)?;
    let delta = quat_from_euler(pitch, yaw, roll);
    local.rot = quat_normalize(quat_mul(local.rot, delta));
    if view.write_local(slot, local) {
        Some(bone_idx)
    } else {
        None
    }
}

/// Applies a playful right-arm slap/pat swing to `ped` at normalized phase `t` in `0.0..=1.0`.
fn pose_slap_swing(ped: &Ped<'_>, t: f32) {
    let skel = native_mesh::ped_skeleton(ped);
    if skel == 0 {
        return;
    }
    let Some(mut view) = (unsafe { SkeletonBufferView::from_skeleton(skel) }) else {
        return;
    };
    let env = smooth_pulse(t);
    if env < 0.01 {
        return;
    }
    // Quick wind-up (`t < 0.35`), brisk forward pat (`0.35..0.75`), smooth recovery.
    let swing = if t < 0.35 {
        -0.35 * smooth_pulse(t / 0.35)
    } else {
        1.0 * smooth_pulse((t - 0.35) / 0.65)
    };
    let mut dirty = Vec::with_capacity(5);
    if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_SPINE2, 0.0, 0.12 * swing, 0.0) {
        dirty.push(i);
    }
    if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_SPINE3, 0.06 * env, 0.16 * swing, 0.0) {
        dirty.push(i);
    }
    if let Some(i) = add_bone_euler(
        &mut view,
        skel,
        skel_bones::SKEL_R_UPPER_ARM,
        0.55 * env,
        0.75 * swing,
        -0.25 * env,
    ) {
        dirty.push(i);
    }
    if let Some(i) = add_bone_euler(
        &mut view,
        skel,
        skel_bones::SKEL_R_FOREARM,
        0.30 * env,
        0.45 * swing,
        0.0,
    ) {
        dirty.push(i);
    }
    if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_R_HAND, 0.25 * swing, 0.0, 0.15 * env) {
        dirty.push(i);
    }
    if !dirty.is_empty() {
        view.propagate_bones(&dirty);
    }
}

/// Applies the partner's reaction pose (good-terms playful laugh/nod or bad-terms annoyed head-shake)
/// on `ped` at elapsed seconds `elapsed_s` (total duration ~1.25s).
fn pose_partner_reaction(ped: &Ped<'_>, elapsed_s: f32, good_terms: bool, slap_back: bool) {
    let skel = native_mesh::ped_skeleton(ped);
    if skel == 0 {
        return;
    }
    let Some(mut view) = (unsafe { SkeletonBufferView::from_skeleton(skel) }) else {
        return;
    };

    let mut dirty = Vec::with_capacity(6);
    if good_terms {
        // Playful little startle + happy laugh nod over 0.20s..1.20s.
        let t = ((elapsed_s - 0.18) / 1.02).clamp(0.0, 1.0);
        let env = smooth_pulse(t);
        if env > 0.01 {
            // Double cheerful nod pulse.
            let nod = smooth_pulse(frac01(t * 2.0)) * 0.26 * env;
            let tilt = 0.14 * env;
            if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_SPINE3, -0.06 * env, 0.0, 0.05 * env) {
                dirty.push(i);
            }
            if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_HEAD, nod, 0.10 * env, tilt) {
                dirty.push(i);
            }
        }
    } else {
        // Annoyed head-shake over 0.20s..1.30s.
        let t = ((elapsed_s - 0.18) / 1.12).clamp(0.0, 1.0);
        let env = smooth_pulse(t);
        if env > 0.01 {
            // Oscillate left-right head shake smoothly without libm.
            let phase = frac01(t * 3.0);
            let dir = if phase < 0.5 {
                smooth_pulse(phase * 2.0)
            } else {
                -smooth_pulse((phase - 0.5) * 2.0)
            };
            if let Some(i) = add_bone_euler(&mut view, skel, skel_bones::SKEL_HEAD, -0.08 * env, 0.34 * dir * env, 0.0) {
                dirty.push(i);
            }
        }
        // Optional playful slap-back arm swing (0.45s..0.95s).
        if slap_back && elapsed_s >= 0.45 && elapsed_s <= 0.95 {
            let st = (elapsed_s - 0.45) / 0.50;
            let senv = smooth_pulse(st);
            if senv > 0.01 {
                if let Some(i) = add_bone_euler(
                    &mut view,
                    skel,
                    skel_bones::SKEL_R_UPPER_ARM,
                    0.50 * senv,
                    0.70 * senv,
                    -0.20 * senv,
                ) {
                    dirty.push(i);
                }
                if let Some(i) = add_bone_euler(
                    &mut view,
                    skel,
                    skel_bones::SKEL_R_FOREARM,
                    0.28 * senv,
                    0.42 * senv,
                    0.0,
                ) {
                    dirty.push(i);
                }
            }
        }
    }
    if !dirty.is_empty() {
        view.propagate_bones(&dirty);
    }
}

struct ActiveSequence {
    started_ms: u64,
    duration_ms: u64,
    partner_addr: usize,
    partner_role: PartnerRole,
    good_terms: bool,
    slap_back: bool,
    impact_sfx_played: bool,
    slap_back_sfx_played: bool,
    facial: FacialController,
}

// ---------------------------------------------------------------------------
// Mod runtime state & partner discovery
// ---------------------------------------------------------------------------

struct ModState {
    relationship: RelationshipState,
    cooldown: CooldownState,
    mutual_mode: bool,
    bad_terms_slap_back: bool,
    range_idx: usize,
    flavor_counter: usize,
    last_partner_addr: usize,
    last_partner_health: Option<i32>,
    last_player_fired_ms: u32,
    active_seq: Option<ActiveSequence>,
    watcher_task: Option<TaskId>,
    anim_task: Option<TaskId>,
}

impl ModState {
    fn new() -> Self {
        Self {
            relationship: RelationshipState::default(),
            cooldown: CooldownState::default(),
            mutual_mode: true,
            bad_terms_slap_back: true,
            range_idx: DEFAULT_RANGE_IDX,
            flavor_counter: 0,
            last_partner_addr: 0,
            last_partner_health: None,
            last_player_fired_ms: 0,
            active_seq: None,
            watcher_task: None,
            anim_task: None,
        }
    }

    fn interaction_range(&self) -> f32 {
        RANGE_PRESETS[self.range_idx % RANGE_PRESETS.len()]
    }

    fn load_store(&mut self, g: &Game<'_>) {
        let store = g.store();
        if let Some(v) = store.get_i64(STORE_RELATIONSHIP) {
            self.relationship.set_level(v as i32);
        }
        if let Some(v) = store.get_bool(STORE_MUTUAL_MODE) {
            self.mutual_mode = v;
        }
        if let Some(v) = store.get_bool(STORE_SLAP_BACK) {
            self.bad_terms_slap_back = v;
        }
        if let Some(v) = store.get_i64(STORE_RANGE_IDX) {
            if v >= 0 && (v as usize) < RANGE_PRESETS.len() {
                self.range_idx = v as usize;
            }
        }
    }

    fn save_store(&self, g: &Game<'_>) {
        let store = g.store();
        let _ = store.set(STORE_RELATIONSHIP, self.relationship.level);
        let _ = store.set(STORE_MUTUAL_MODE, self.mutual_mode);
        let _ = store.set(STORE_SLAP_BACK, self.bad_terms_slap_back);
        let _ = store.set(STORE_RANGE_IDX, self.range_idx);
    }
}

fn role_from_model(m: Model) -> Option<PartnerRole> {
    if m == JASON_MODEL {
        Some(PartnerRole::Jason)
    } else if m == LUCIA_MODEL {
        Some(PartnerRole::Lucia)
    } else {
        None
    }
}

struct DetectedPartner<'g> {
    ped: Ped<'g>,
    role: PartnerRole,
    distance: f32,
}

/// Finds the active protagonist's partner ped within `max_range` meters.
///
/// 1. Checks GTA VI's `NATIVE_VI_GET_SECONDARY_PLAYER_PED` (`0xDA47_D31E_9BE2_9968`), which works
///    even when the player or partner has been model-swapped via Appearance Menu / Character Swap.
/// 2. Falls back to scanning nearby peds for the opposite protagonist model (or either protagonist
///    model if the player is currently model-swapped).
fn find_partner_within<'g>(g: &'g Game<'g>, max_range: f32) -> Option<(Option<PartnerRole>, DetectedPartner<'g>)> {
    let me = g.player().ok()?;
    let my_addr = me.entity().address();
    let my_pos = me.position().ok()?;
    let player_role = me.model().ok().and_then(role_from_model);

    // 1. Secondary protagonist native first (works across Appearance Menu / Character Swap).
    if let Some(res) = unsafe { g.call_by_hash(NATIVE_VI_GET_SECONDARY_PLAYER_PED, &Args::new(), 2) } {
        let h = res.handle();
        if let Ok(ent) = g.entity_from_handle(h) {
            if let Some(ped) = ent.as_ped() {
                if ped.entity().address() != my_addr && ped.is_alive() {
                    if let Ok(pos) = ped.position() {
                        let dist = my_pos.distance(pos);
                        if dist <= max_range {
                            let role = ped
                                .model()
                                .ok()
                                .and_then(role_from_model)
                                .unwrap_or(match player_role {
                                    Some(PartnerRole::Jason) => PartnerRole::Lucia,
                                    Some(PartnerRole::Lucia) => PartnerRole::Jason,
                                    _ => PartnerRole::Partner,
                                });
                            return Some((player_role, DetectedPartner { ped, role, distance: dist }));
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback: scan nearby peds for Jason / Lucia model hash.
    let target_role = match player_role {
        Some(PartnerRole::Jason) => Some(PartnerRole::Lucia),
        Some(PartnerRole::Lucia) => Some(PartnerRole::Jason),
        _ => None,
    };

    let mut best: Option<DetectedPartner<'g>> = None;
    if let Ok(peds) = g.nearby_peds(max_range) {
        for ped in peds {
            if ped.entity().address() == my_addr || !ped.is_alive() {
                continue;
            }
            let Some(role) = ped.model().ok().and_then(role_from_model) else {
                continue;
            };
            if let Some(want) = target_role {
                if role != want {
                    continue;
                }
            }
            let Ok(pos) = ped.position() else { continue };
            let dist = my_pos.distance(pos);
            if dist <= max_range && best.as_ref().is_none_or(|b| dist < b.distance) {
                best = Some(DetectedPartner { ped, role, distance: dist });
            }
        }
    }

    best.map(|p| (player_role, p))
}

fn find_ped_by_addr<'g>(g: &'g Game<'g>, addr: usize) -> Option<Ped<'g>> {
    if addr == 0 {
        return None;
    }
    for ped in g.peds() {
        if ped.entity().address() == addr && ped.is_alive() {
            return Some(ped);
        }
    }
    None
}

fn is_ped_in_combat(g: &Game<'_>, ped: &Ped<'_>) -> bool {
    ped.task_of(TaskKind::FIGHT)
        .map(|t| t.status(g).is_active())
        .unwrap_or(false)
}

fn is_player_facing_pos(player_pos: Vec3, player_heading_rad: f32, target_pos: Vec3) -> bool {
    let dx = target_pos.x - player_pos.x;
    let dy = target_pos.y - player_pos.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq < 0.001 {
        return true;
    }
    // GTA heading: 0 = +Y (North), pi/2 = -X (West).
    let fwd = viper_rt::math::forward(player_heading_rad);
    let dot = fwd.x * dx + fwd.y * dy;
    // Within ~45 degree cone in front of player (cos(45 deg) ~= 0.707; dot^2 > 0.5 * len_sq).
    dot > 0.0 && (dot * dot) >= 0.5 * len_sq
}

// ---------------------------------------------------------------------------
// Slap execution & animation loop
// ---------------------------------------------------------------------------

fn trigger_partner_slap(g: &Game<'_>, state: &Rc<RefCell<ModState>>) -> Result<()> {
    let now = g.now_ms();

    if g.cutscene_active() {
        let _ = g.notify("Partner Slap: unavailable during a cutscene.");
        return Ok(());
    }

    let me = g.player()?;
    if !me.is_alive() || me.death_state().unwrap_or(DeathState::Alive) != DeathState::Alive {
        return Ok(());
    }
    if me.vehicle()?.is_some() {
        let _ = g.notify("Partner Slap: step out of the vehicle first.");
        return Ok(());
    }

    let (range, mutual_mode) = {
        let st = state.borrow();
        (st.interaction_range(), st.mutual_mode)
    };

    let Some((player_role, partner)) = find_partner_within(g, range) else {
        let _ = g.notify(&format!("Partner Slap: no partner within {:.1}m.", range));
        return Ok(());
    };

    if !is_pair_allowed(player_role, partner.role, mutual_mode) {
        let _ = g.notify("Partner Slap: enable Mutual Mode to slap Jason as Lucia.");
        return Ok(());
    }

    if partner.ped.vehicle()?.is_some() {
        let _ = g.notify(&format!(
            "Partner Slap: {} is inside a vehicle.",
            partner.role.display_name()
        ));
        return Ok(());
    }
    if partner.ped.death_state().unwrap_or(DeathState::Alive) != DeathState::Alive {
        return Ok(());
    }

    // Refuse during active combat or while aiming/shooting.
    let player_ped = me.entity().as_ped();
    let player_in_combat = player_ped.as_ref().is_some_and(|p| is_ped_in_combat(g, p));
    let partner_in_combat = is_ped_in_combat(g, &partner.ped);
    let armed_and_aiming = player_ped
        .as_ref()
        .and_then(|p| p.is_armed().ok())
        .unwrap_or(false)
        && (controls::pressed(g, controls::AIM) || controls::pressed(g, controls::ATTACK));
    if player_in_combat || partner_in_combat || armed_and_aiming {
        let _ = g.notify("Partner Slap: not while in combat!");
        return Ok(());
    }

    // Check 3s cooldown & apply relationship scoring.
    let (outcome, slap_back, flavor_idx) = {
        let mut st = state.borrow_mut();
        if let Err(rem_ms) = st.cooldown.try_trigger(now, SLAP_COOLDOWN_MS) {
            let secs = (rem_ms + 999) / 1000;
            let _ = g.notify(&format!("Partner Slap: cooldown ({secs}s)..."));
            return Ok(());
        }
        let outcome = st.relationship.apply_slap(now);
        let slap_back = st.bad_terms_slap_back;
        let flavor_idx = st.flavor_counter;
        st.flavor_counter = st.flavor_counter.wrapping_add(1);
        st.save_store(g);
        (outcome, slap_back, flavor_idx)
    };

    // Keep partner friendly & non-lethal: never injure, ensure Companion relationship & no combat task.
    let _ = partner.ped.set_relationship_group(RelationshipGroup::PLAYER);
    let _ = g.set_relationship_both(
        RelationshipGroup::PLAYER,
        RelationshipGroup::PLAYER,
        Relationship::Companion,
    );
    if let Ok(t) = partner.ped.task_of(TaskKind::FIGHT) {
        if t.status(g).is_active() {
            t.cancel(g);
        }
    }

    // Orient both toward each other smoothly.
    if let Some(ref p_ped) = player_ped {
        let _ = p_ped.face(&partner.ped.entity(), Some(900));
    }
    let _ = partner.ped.face(&me.entity(), Some(1400));

    // Set up partner facial expression controller.
    let mut facial = FacialController::new();
    facial.enabled = true;
    facial.set_preset(if outcome.is_good() {
        match partner.role {
            PartnerRole::Jason => FacialPreset::Smirk,
            _ => FacialPreset::Happy,
        }
    } else {
        FacialPreset::Angry
    });

    // Subtle initial impact cue + toast.
    let _ = audio::play_frontend(
        g,
        MENU_SOUNDS,
        if outcome.is_good() { SOUND_OK } else { SOUND_NO },
    );
    let toast = format_slap_toast(partner.role, outcome, slap_back, flavor_idx);
    let _ = g.notify(&toast);
    viper::log!("partner-slap: {toast}");

    // Start the real-time skeletal & facial animation sequence (~1.3s).
    let partner_addr = partner.ped.entity().address();
    let duration_ms = if outcome.is_good() { 1_250 } else { 1_350 };
    {
        let mut st = state.borrow_mut();
        st.active_seq = Some(ActiveSequence {
            started_ms: now,
            duration_ms,
            partner_addr,
            partner_role: partner.role,
            good_terms: outcome.is_good(),
            slap_back,
            impact_sfx_played: true,
            slap_back_sfx_played: false,
            facial,
        });
    }
    ensure_anim_loop(g, state);
    Ok(())
}

fn ensure_anim_loop(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    if state.borrow().anim_task.is_some() {
        return;
    }
    let st_cl = Rc::clone(state);
    let id = g.every(25, move |g| {
        let now = g.now_ms();
        let mut st = st_cl.borrow_mut();
        let Some(seq) = st.active_seq.as_mut() else {
            st.anim_task = None;
            return Ok(Flow::Stop);
        };
        let elapsed_ms = now.saturating_sub(seq.started_ms);
        if elapsed_ms >= seq.duration_ms || g.cutscene_active() {
            st.active_seq = None;
            st.anim_task = None;
            return Ok(Flow::Stop);
        }

        let elapsed_s = elapsed_ms as f32 * 0.001;

        // 1. Player right-arm slap/pat swing over 0.00s..0.48s.
        if elapsed_s <= 0.48 {
            if let Ok(me) = g.player() {
                if let Some(p_ped) = me.entity().as_ped() {
                    pose_slap_swing(&p_ped, elapsed_s / 0.48);
                }
            }
        }

        // 2. Partner reaction body + facial expression.
        if let Some(partner) = find_ped_by_addr(g, seq.partner_addr) {
            pose_partner_reaction(&partner, elapsed_s, seq.good_terms, seq.slap_back);
            // Smoothly fade facial intensity in and out over the reaction window.
            let f_t = (elapsed_s / (seq.duration_ms as f32 * 0.001)).clamp(0.0, 1.0);
            seq.facial.pose.intensity = smooth_pulse(f_t);
            let _ = seq.facial.apply_to_ped(&partner, elapsed_s);

            // Second tactile cue when partner slaps back on bad terms (~0.68s).
            if !seq.good_terms && seq.slap_back && !seq.slap_back_sfx_played && elapsed_ms >= 680 {
                seq.slap_back_sfx_played = true;
                let _ = audio::play_frontend(g, MENU_SOUNDS, SOUND_NO);
                let _ = partner.face(&g.player().map(|p| p.entity()).unwrap_or_else(|_| partner.entity()), Some(800));
            }
        }

        let _ = seq.partner_role;
        let _ = seq.impact_sfx_played;
        Ok(Flow::Continue)
    });
    state.borrow_mut().anim_task = Some(id);
}

// ---------------------------------------------------------------------------
// Background tension watcher (detects aiming, shooting near, or hurting partner)
// ---------------------------------------------------------------------------

fn tick_tension_watcher(g: &Game<'_>, state: &Rc<RefCell<ModState>>) {
    if g.cutscene_active() {
        return;
    }
    let Ok(me) = g.player() else { return };
    if !me.is_alive() {
        return;
    }
    let Some((_, partner)) = find_partner_within(g, 12.0) else {
        let mut st = state.borrow_mut();
        st.last_partner_addr = 0;
        st.last_partner_health = None;
        return;
    };

    let now = g.now_ms();
    let partner_addr = partner.ped.entity().address();
    let partner_hp = partner.ped.health().ok();
    let my_pos = me.position().ok();
    let my_heading = me.heading().ok();
    let partner_pos = partner.ped.position().ok();
    let player_ped = me.entity().as_ped();

    let mut st = state.borrow_mut();

    // 1. Check if partner took damage while player was right next to them (bump/hit).
    let same_partner = st.last_partner_addr == partner_addr;
    if same_partner {
        if let (Some(prev_hp), Some(cur_hp)) = (st.last_partner_health, partner_hp) {
            if cur_hp < prev_hp && partner.distance <= 3.5 {
                if st.relationship.record_hostility(now, 5) {
                    st.save_store(g);
                }
            }
        }
    }
    st.last_partner_addr = partner_addr;
    st.last_partner_health = partner_hp;

    // 2. Check if player fired a weapon close to partner.
    if let Some(ref p_ped) = player_ped {
        if let Ok(fired) = p_ped.last_fired_ms() {
            if fired != 0 && fired != st.last_player_fired_ms {
                st.last_player_fired_ms = fired;
                if partner.distance <= 8.0 {
                    if st.relationship.record_hostility(now, 3) {
                        st.save_store(g);
                    }
                }
            }
        }

        // 3. Check if player is aiming a weapon directly at the partner.
        if p_ped.is_armed().unwrap_or(false) && controls::pressed(g, controls::AIM) {
            if let (Some(mp), Some(mh), Some(pp)) = (my_pos, my_heading, partner_pos) {
                if is_player_facing_pos(mp, mh, pp) {
                    if st.relationship.record_hostility(now, 2) {
                        st.save_store(g);
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// In-Game Menu (`Partner Slap v0.1.0`)
// ---------------------------------------------------------------------------

struct PartnerSlapMenu {
    state: Rc<RefCell<ModState>>,
    last_tick_ms: u64,
}

impl PartnerSlapMenu {
    fn build_main_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let now = g.now_ms();
        let st = self.state.borrow();
        let range = st.interaction_range();
        let partner_detail = match find_partner_within(g, range) {
            Some((_, p)) => format!("{} ({:.1}m)", p.role.display_name(), p.distance),
            None => format!("None in {:.1}m", range),
        };
        let rel_detail = format!(
            "{}/100 ({})",
            st.relationship.level,
            st.relationship.status_label(now)
        );

        let mut rows = Vec::with_capacity(5);
        rows.push(
            Row::action("Slap Partner Now")
                .detail(partner_detail)
                .description("Playfully slap your partner (or press Alt+G in-game)."),
        );
        rows.push(
            Row::submenu("Relationship Level")
                .detail(rel_detail)
                .description("Inspect or adjust Jason & Lucia's relationship score (+/- for testing)."),
        );
        rows.push(
            Row::toggle("Mutual Mode (Jason <-> Lucia)", st.mutual_mode)
                .description("Allow both Jason -> Lucia and Lucia -> Jason interactions."),
        );
        rows.push(
            Row::toggle("Bad-Terms Slap Back", st.bad_terms_slap_back)
                .description("When on bad terms, your partner playfully slaps back."),
        );
        rows.push(
            Row::action("Interaction Range")
                .detail(format!("{:.1}m", range))
                .description("Cycle max partner distance (2.0m / 2.5m / 3.5m)."),
        );
        rows
    }

    fn build_relationship_rows(&self, g: &Game<'_>) -> Vec<Row> {
        let now = g.now_ms();
        let st = self.state.borrow();
        let status = format!(
            "{}/100 ({})",
            st.relationship.level,
            st.relationship.status_label(now)
        );
        let mut rows = Vec::with_capacity(5);
        rows.push(
            Row::action("Increase Relationship (+5)")
                .detail(status.clone())
                .description("Raise relationship score by +5 (capped at 100)."),
        );
        rows.push(
            Row::action("Decrease Relationship (-5)")
                .detail(status)
                .description("Lower relationship score by -5 (floored at 0)."),
        );
        rows.push(
            Row::action("Set Good Terms (70/100)")
                .description("Reset relationship to default good terms (70) and clear tension."),
        );
        rows.push(
            Row::action("Set Tense (35/100)")
                .description("Set relationship to 35/100 to test bad-terms reactions."),
        );
        rows.push(
            Row::action("Clear Recent Tension")
                .detail(if st.relationship.is_recently_hostile(now) {
                    "Active"
                } else {
                    "Clear"
                })
                .description("Clear temporary hostility flag caused by aiming/shooting near partner."),
        );
        rows
    }

    fn refresh(&self, g: &Game<'_>, menu: &mut Menu) {
        let Some(page_id) = menu.page().map(|p| p.id) else {
            return;
        };
        let rows = match page_id {
            PAGE_RELATIONSHIP => self.build_relationship_rows(g),
            _ => self.build_main_rows(g),
        };
        if let Some(p) = menu.page_mut() {
            p.set_rows(rows);
        }
    }
}

impl MenuHandler for PartnerSlapMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        self.last_tick_ms = g.now_ms();
        Ok(Page::new(PAGE_MAIN, "Partner Slap v0.1.0", self.build_main_rows(g)))
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        let now = g.now_ms();
        if now.saturating_sub(self.last_tick_ms) >= 350 {
            self.last_tick_ms = now;
            self.refresh(g, menu);
        }
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SLAP_NOW,
            } => {
                trigger_partner_slap(g, &self.state)?;
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_RELATIONSHIP,
            } => {
                menu.push(Page::new(
                    PAGE_RELATIONSHIP,
                    "Relationship Level",
                    self.build_relationship_rows(g),
                ));
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_MUTUAL_MODE,
                on,
            } => {
                let mut st = self.state.borrow_mut();
                st.mutual_mode = on;
                st.save_store(g);
                drop(st);
                self.refresh(g, menu);
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_SLAP_BACK,
                on,
            } => {
                let mut st = self.state.borrow_mut();
                st.bad_terms_slap_back = on;
                st.save_store(g);
                drop(st);
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_RANGE,
            } => {
                let mut st = self.state.borrow_mut();
                st.range_idx = (st.range_idx + 1) % RANGE_PRESETS.len();
                st.save_store(g);
                drop(st);
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_RELATIONSHIP,
                row: REL_ROW_PLUS_5,
            } => {
                let mut st = self.state.borrow_mut();
                let lvl = st.relationship.adjust(5);
                st.save_store(g);
                drop(st);
                let _ = g.notify(&format!("Relationship: {lvl}/100"));
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_RELATIONSHIP,
                row: REL_ROW_MINUS_5,
            } => {
                let mut st = self.state.borrow_mut();
                let lvl = st.relationship.adjust(-5);
                st.save_store(g);
                drop(st);
                let _ = g.notify(&format!("Relationship: {lvl}/100"));
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_RELATIONSHIP,
                row: REL_ROW_SET_GOOD,
            } => {
                let mut st = self.state.borrow_mut();
                st.relationship.set_level(RELATIONSHIP_DEFAULT);
                st.relationship.clear_tension();
                st.save_store(g);
                drop(st);
                let _ = g.notify("Relationship set to 70/100 (Good Terms)");
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_RELATIONSHIP,
                row: REL_ROW_SET_TENSE,
            } => {
                let mut st = self.state.borrow_mut();
                st.relationship.set_level(35);
                st.save_store(g);
                drop(st);
                let _ = g.notify("Relationship set to 35/100 (Tense)");
                self.refresh(g, menu);
            }
            Event::Selected {
                page: PAGE_RELATIONSHIP,
                row: REL_ROW_CLEAR_TENSION,
            } => {
                let mut st = self.state.borrow_mut();
                st.relationship.clear_tension();
                drop(st);
                let _ = g.notify("Recent tension cleared");
                self.refresh(g, menu);
            }
            _ => {}
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

fn register(m: &mut Mod) {
    m.author("VIper Community");
    let state = Rc::new(RefCell::new(ModState::new()));

    // Standardized mod menu (launcher auto-assigns a free F5-F12 key in Key Bindings).
    let s_menu = Rc::clone(&state);
    m.mod_menu(PartnerSlapMenu {
        state: s_menu,
        last_tick_ms: 0,
    });

    // Playful slap hotkey (default Alt+G, auto-seeded into mods/viper_partner_slap.toml).
    let s_action = Rc::clone(&state);
    m.action("slap_partner", Chord::new(Key::G).alt(), move |g| {
        trigger_partner_slap(g, &s_action)
    });

    // Startup: seed TOML keybind, load persisted relationship, start tension watcher.
    let s_start = Rc::clone(&state);
    m.on_start(move |g| {
        #[cfg(not(test))]
        ensure_launcher_keybindings_seeded();

        {
            let mut st = s_start.borrow_mut();
            st.load_store(g);
            if let Some(old) = st.watcher_task.take() {
                g.cancel(old);
            }
        }
        let s_watch = Rc::clone(&s_start);
        let task = g.every(250, move |g| {
            tick_tension_watcher(g, &s_watch);
            Ok(Flow::Continue)
        });
        s_start.borrow_mut().watcher_task = Some(task);
        viper::log!(
            "partner-slap v0.1.0 ready (relationship={}/100, range={:.1}m, hotkey={})",
            s_start.borrow().relationship.level,
            s_start.borrow().interaction_range(),
            DEFAULT_KEY_SLAP_PARTNER
        );
        Ok(())
    });

    // Hot-reload cleanup.
    let s_unload = Rc::clone(&state);
    m.on_unload(move |g| {
        let mut st = s_unload.borrow_mut();
        st.save_store(g);
        if let Some(id) = st.watcher_task.take() {
            g.cancel(id);
        }
        if let Some(id) = st.anim_task.take() {
            g.cancel(id);
        }
        st.active_seq = None;
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// Host unit tests (`cargo test --lib --target aarch64-apple-darwin`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn good_terms_slap_strengthens_and_caps_at_100() {
        let mut rel = RelationshipState::default();
        assert_eq!(rel.level, 70);
        assert!(rel.is_good_terms(1_000));

        let out = rel.apply_slap(1_000);
        assert_eq!(
            out,
            SlapOutcome::GoodTerms {
                delta: 3,
                new_level: 73
            }
        );
        assert_eq!(rel.level, 73);

        rel.set_level(99);
        let capped = rel.apply_slap(5_000);
        assert_eq!(
            capped,
            SlapOutcome::GoodTerms {
                delta: 3,
                new_level: 100
            }
        );
        assert_eq!(rel.level, 100);
    }

    #[test]
    fn bad_terms_slap_damages_and_floors_at_0() {
        let mut rel = RelationshipState::new(47);
        assert!(!rel.is_good_terms(1_000));

        let out = rel.apply_slap(1_000);
        assert_eq!(
            out,
            SlapOutcome::BadTerms {
                delta: -5,
                new_level: 42
            }
        );
        assert_eq!(rel.level, 42);
        assert!(rel.is_recently_hostile(1_000));

        rel.set_level(3);
        let floored = rel.apply_slap(20_000);
        assert_eq!(
            floored,
            SlapOutcome::BadTerms {
                delta: -5,
                new_level: 0
            }
        );
        assert_eq!(rel.level, 0);
    }

    #[test]
    fn recent_hostility_overrides_good_relationship_until_expired() {
        let mut rel = RelationshipState::new(85);
        assert!(rel.is_good_terms(10_000));

        assert!(rel.record_hostility(10_000, 3));
        assert_eq!(rel.level, 82);
        // Even though level >= 50, recent hostility forces bad terms for 30s.
        assert!(!rel.is_good_terms(15_000));
        // Throttled within 5s window: does not subtract again immediately.
        assert!(!rel.record_hostility(12_000, 3));
        assert_eq!(rel.level, 82);

        let bad = rel.apply_slap(20_000);
        assert_eq!(
            bad,
            SlapOutcome::BadTerms {
                delta: -5,
                new_level: 77
            }
        );

        // Once tension window expires, good terms resume automatically.
        assert!(rel.is_good_terms(50_000));
        let good = rel.apply_slap(50_000);
        assert_eq!(
            good,
            SlapOutcome::GoodTerms {
                delta: 3,
                new_level: 80
            }
        );
    }

    #[test]
    fn cooldown_enforces_three_second_window() {
        let mut cd = CooldownState::default();
        assert_eq!(cd.try_trigger(1_000, SLAP_COOLDOWN_MS), Ok(()));
        assert_eq!(cd.try_trigger(2_200, SLAP_COOLDOWN_MS), Err(1_800));
        assert_eq!(cd.try_trigger(3_999, SLAP_COOLDOWN_MS), Err(1));
        assert_eq!(cd.try_trigger(4_000, SLAP_COOLDOWN_MS), Ok(()));
    }

    #[test]
    fn mutual_mode_gates_lucia_to_jason_cleanly() {
        assert!(is_pair_allowed(Some(PartnerRole::Jason), PartnerRole::Lucia, false));
        assert!(!is_pair_allowed(Some(PartnerRole::Lucia), PartnerRole::Jason, false));
        assert!(is_pair_allowed(Some(PartnerRole::Lucia), PartnerRole::Jason, true));
        assert!(is_pair_allowed(Some(PartnerRole::Jason), PartnerRole::Lucia, true));
        assert!(is_pair_allowed(None, PartnerRole::Partner, true));
    }

    #[test]
    fn toml_keybind_seeding_adds_alt_g_without_overwriting_user_bindings() {
        let fresh = seed_missing_keybindings_toml("").expect("should seed empty file");
        let (cfg, _) = Config::parse(&fresh);
        assert_eq!(cfg.get("keys.slap_partner"), Some("Alt+G"));

        let with_menu = "[keys]\nmenu = \"F7\"\n";
        let seeded = seed_missing_keybindings_toml(with_menu).expect("should add slap_partner");
        let (cfg2, _) = Config::parse(&seeded);
        assert_eq!(cfg2.get("keys.menu"), Some("F7"));
        assert_eq!(cfg2.get("keys.slap_partner"), Some("Alt+G"));

        let custom = "[keys]\nmenu = \"F7\"\nslap_partner = \"Ctrl+G\"\n";
        assert_eq!(seed_missing_keybindings_toml(custom), None);
    }

    #[test]
    fn toast_messages_include_partner_name_and_score() {
        let good = format_slap_toast(
            PartnerRole::Lucia,
            SlapOutcome::GoodTerms {
                delta: 3,
                new_level: 73,
            },
            true,
            0,
        );
        assert_eq!(good, "Lucia laughed! Relationship: 73/100 (+3)");

        let good_jason = format_slap_toast(
            PartnerRole::Jason,
            SlapOutcome::GoodTerms {
                delta: 3,
                new_level: 73,
            },
            true,
            0,
        );
        assert_eq!(good_jason, "Jason smirked! Relationship: 73/100 (+3)");

        let bad = format_slap_toast(
            PartnerRole::Lucia,
            SlapOutcome::BadTerms {
                delta: -5,
                new_level: 42,
            },
            false,
            0,
        );
        assert_eq!(bad, "Lucia wasn't having it! Relationship: 42/100 (-5)");
    }
}
