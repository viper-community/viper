//! Auto Drive: the player's own driver drives the car to the map waypoint or active mission
//! objective marker along the roads.
//!
//! The way GTA V's autopilot scripts do it: the player ped gets the game's road driving task
//! (`TASK_VEHICLE_DRIVE_TO_COORD`, the road-following one, not the navmesh straight line) with a
//! driving style: law-abiding (GTA V's strict stop-for-cars `262307`: stops for cars, peds and red
//! lights, steers around road objects, keeps its lane without backing up around stopped cars)
//! or criminal (GTA V's "rushed" 1074528293 plus oncoming-lane overtaking: no lights, weaves
//! through traffic). The task finds its own way over the road network to the target's road node;
//! while moving, it checks every [`REORDER_TICKS`] whether a far target's road node has streamed
//! in and moved meaningfully (never re-issuing while stopped at a red light or in traffic, which
//! would reset the junction path node and make the car reverse on green). Steering, braking or the
//! hotkey again hands the car back.
//!
//! Hotkey (`Home` by default):
//! - Single-tap: starts Auto-Drive to the manual purple waypoint (or falls back to the active
//!   mission marker when `Auto-Drive: Mission Markers` is On); stops if already active.
//! - Double-tap within [`DOUBLE_TAP_WINDOW_MS`] (`450 ms`): explicitly targets the active mission
//!   marker right away (from idle or even while already driving to a manual waypoint).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};

use viper::__private::rt::engine;
use viper::commands::Args;
use viper::controls::{self, Control};
use viper::menu::{Menu, Page, Row, RowValue, Status};
use viper::{Error, Flow, Game, Ped, Result, ScriptHandle, Vec3, Vehicle};

use crate::mission_markers::{self, MissionMarker};

/// The Auto Drive page.
pub const PAGE: u32 = 440;

/// Maximum interval (ms) between two presses of the Auto-Drive hotkey to count as a double-tap.
pub const DOUBLE_TAP_WINDOW_MS: u64 = 450;

const TASK_VEHICLE_DRIVE_TO_COORD: u64 = 0x9A62_8858_1D5D_55D0;

/// (vec3, *vec4 out, *f32 heading out, i32 node type, f32, bool) -> bool.
const GET_CLOSEST_VEHICLE_NODE_WITH_HEADING: u64 = 0x34DB_CCAB_DC30_02B3;
/// (ped, bool). Unlike the immediate clear it never pulls the ped out of the car.
const CLEAR_PED_TASKS: u64 = 0xE950_0D32_1E10_C3ED;
/// (ped, vehicle, i32 action, i32 ms): action 1 brakes.
const TASK_VEHICLE_TEMP_ACTION: u64 = 0x4CC6_1ED6_3BD6_2311;
const SET_DRIVER_ABILITY: u64 = 0xFBD0_3A3C_4E6A_0057;
const SET_DRIVER_AGGRESSIVENESS: u64 = 0x35EF_B1C3_58CE_09F7;

/// GTA V's strict law-abiding driving style with smooth junction turning
/// (`DRIVINGMODE_STOPFORCARS_STRICT | DF_SteerAroundObjects | DF_UseStringPullingAtJunctions`,
/// 33_816_739 = 0x0204_00A3): stop for cars and peds, steer around road objects, stop at red
/// lights, use short-cut links, and use string-pulling at junctions for smooth turns. Deliberately
/// omits `DF_SteerAroundStationaryVehicles` (8) and `DF_ChangeLanesAroundObstructions` (524288)
/// so the AI never backs up or pulls around cars stopped in front of it at a red light.
const STYLE_LAW: u32 = 262_307 | 0x0200_0000;
/// GTA V's "rushed" style (1074528293: swerve around cars, stop for nothing, force joining the road
/// in its direction, short-cuts, lane changes) plus driving into oncoming traffic to overtake.
const STYLE_CRIMINAL: u32 = 1_074_528_293 | 0x200;
/// Adjust the cruise speed to the road's speed limit (GTA V `AdjustCruiseSpeedBasedOnRoadSpeed`).
const STYLE_ROAD_SPEED: u32 = 0x4000;
/// When standing still for a while: also swerve around every car and go off-road around them.
const STYLE_UNSTUCK: u32 = 0x4 | 0x100;

/// The speed presets (km/h; 0 = the roads' own limits, `CUSTOM` = the custom row).
const SPEEDS_KMH: [u32; 6] = [0, 50, 80, 120, 160, CUSTOM];
const CUSTOM: u32 = u32::MAX;
const CUSTOM_MIN_KMH: i64 = 20;
const CUSTOM_MAX_KMH: i64 = 300;
/// The cruise cap when following the roads' limits (km/h; ~68 mph — highway pace without rough
/// high-speed corner entry while `STYLE_ROAD_SPEED` governs city and arterial limits).
const ROAD_LIMIT_CAP_KMH: f32 = 110.0;
/// RAGE `SET_DRIVER_AGGRESSIVENESS` for Law-abiding mode: `0.25` sits in RAGE's `0.0-0.3` strict
/// traffic-law band (stops cleanly at red lights and takes smooth turns, avoiding `0.5`'s
/// occasional red-light skip and rough turns while staying more responsive than `0.0`).
const AGGRESSIVENESS_LAW: f32 = 0.25;
/// RAGE `SET_DRIVER_AGGRESSIVENESS` for Criminal mode (maximum pace and tightest gaps).
const AGGRESSIVENESS_CRIMINAL: f32 = 1.0;

/// The trip is over this close to the target (metres, on the map).
const ARRIVE_M: f32 = 25.0;
/// While moving, check every this many ticks (20 s) whether a far target's road node streamed in.
const REORDER_TICKS: u32 = 40;
/// Periodic road-node refinement only re-issues the drive task if the snapped road node shifted by
/// more than this (metres), avoiding pointless task resets mid-route.
const REPLAN_NODE_SHIFT_M: f32 = 5.0;
/// Below this speed (m/s) the vehicle counts as standing still.
const STUCK_SPEED: f32 = 1.0;
/// Criminal mode ignores red lights, so standing still for 8 s genuinely means wedged/blocked.
const STUCK_TICKS_CRIMINAL: u32 = 16;
/// Law-abiding mode stops at red lights (often 15-40 s); only treat it as genuinely wedged after
/// 60 s of zero movement so red-light waits never trigger `STYLE_UNSTUCK` or a task reset on green.
const STUCK_TICKS_LAW: u32 = 120;
/// Once unstuck recovery has moved the vehicle this far (metres) while moving, restore normal style.
const UNSTUCK_CLEAR_M: f32 = 15.0;
/// A steer or brake past this (0..1) hands the car back.
const TAKEOVER: f32 = 0.35;
/// How often the trip is checked (ms).
const TICK_MS: u64 = 500;
/// Sentinel meaning no prior hotkey press is pending for double-tap detection.
const NO_PRESS: u64 = u64::MAX;

static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Generation counter incremented whenever a new trip starts so a superseded trip exits silently
/// without tearing down the replacement trip (critical for fast double-tap mission takeover).
static TRIP_GEN: AtomicU32 = AtomicU32::new(0);
/// Allow Auto-Drive to fall back to the active mission marker when no manual waypoint is set.
static MISSION_MARKERS: AtomicBool = AtomicBool::new(true);
/// Experimental closed-loop Custom Smart Auto-Drive (lets player shoot, honk & override steer).
static SMART_MODE: AtomicBool = AtomicBool::new(false);
/// 0 law-abiding, 1 criminal.
static MODE: AtomicU8 = AtomicU8::new(0);
/// Index into [`SPEEDS_KMH`].
static SPEED: AtomicU8 = AtomicU8::new(0);
static CUSTOM_KMH: AtomicU32 = AtomicU32::new(100);
/// Monotonic timestamp (ms) of the previous `auto_drive` hotkey press (`NO_PRESS` if consumed/none).
static LAST_HOTKEY_MS: AtomicU64 = AtomicU64::new(NO_PRESS);

const STEER: Control = Control::named("INPUT_VEH_MOVE_LR");
const BRAKE: Control = Control::named("INPUT_VEH_BRAKE");
const HANDBRAKE: Control = Control::named("INPUT_VEH_HANDBRAKE");

/// How Auto-Drive resolves its destination on each tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetMode {
    /// Manual purple waypoint first; if absent and `Auto-Drive: Mission Markers` is On, falls back
    /// to the active mission marker.
    Auto,
    /// Explicitly targets the active mission marker (ignoring any manual purple waypoint).
    MissionOnly,
}

/// What kind of map destination a trip is currently heading toward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Waypoint,
    MissionMarker,
}

/// Resolved 2D map destination for Auto-Drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResolvedTarget {
    pub x: f32,
    pub y: f32,
    pub kind: TargetKind,
    pub blip_id: Option<u32>,
}

/// Outcome of evaluating the current target on a trip tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetTickOutcome {
    /// Continue driving toward this live target.
    Drive(ResolvedTarget),
    /// Arrived within `arrive_m` of the target.
    Arrived(TargetKind),
    /// Target is gone (waypoint removed or mission marker cleared/completed).
    Lost(TargetKind),
}

/// Action decided by the single-tap vs double-tap (`450 ms`) hotkey state machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Single-tap while idle: start normal Auto-Drive (`TargetMode::Auto`).
    StartAuto,
    /// Single-tap while active: stop Auto-Drive.
    Stop,
    /// Double-tap within [`DOUBLE_TAP_WINDOW_MS`]: explicitly target the active mission marker.
    ForceMission,
}

/// Pure single-tap vs double-tap (`450 ms`) hotkey state machine (unit-testable).
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotkeyDetector {
    last_press_ms: Option<u64>,
}

impl HotkeyDetector {
    pub fn on_press(&mut self, now_ms: u64, currently_active: bool) -> HotkeyAction {
        if let Some(prev) = self.last_press_ms {
            if now_ms.saturating_sub(prev) <= DOUBLE_TAP_WINDOW_MS {
                // Consume the double-tap so a 3rd tap immediately after starts fresh.
                self.last_press_ms = None;
                return HotkeyAction::ForceMission;
            }
        }
        self.last_press_ms = Some(now_ms);
        if currently_active {
            HotkeyAction::Stop
        } else {
            HotkeyAction::StartAuto
        }
    }
}

/// Pure target-resolution rule shared by trip start and both native + Smart Auto-Drive ticks.
pub fn resolve_target_pure(
    mode: TargetMode,
    mission_markers_on: bool,
    waypoint: Option<(f32, f32)>,
    mission_marker: Option<MissionMarker>,
) -> Option<ResolvedTarget> {
    match mode {
        TargetMode::Auto => {
            if let Some((x, y)) = waypoint {
                Some(ResolvedTarget { x, y, kind: TargetKind::Waypoint, blip_id: None })
            } else if mission_markers_on {
                mission_marker.map(|m| ResolvedTarget {
                    x: m.pos.x,
                    y: m.pos.y,
                    kind: TargetKind::MissionMarker,
                    blip_id: Some(m.id),
                })
            } else {
                None
            }
        }
        TargetMode::MissionOnly => mission_marker.map(|m| ResolvedTarget {
            x: m.pos.x,
            y: m.pos.y,
            kind: TargetKind::MissionMarker,
            blip_id: Some(m.id),
        }),
    }
}

/// Pure arrival / target-removed evaluation shared by native and Smart Auto-Drive ticks.
pub fn evaluate_target_tick(
    here: Vec3,
    target: Option<ResolvedTarget>,
    last_kind: TargetKind,
    arrive_m: f32,
) -> TargetTickOutcome {
    let Some(t) = target else {
        return TargetTickOutcome::Lost(last_kind);
    };
    if flat(here.x, here.y, t.x, t.y) <= arrive_m {
        return TargetTickOutcome::Arrived(t.kind);
    }
    TargetTickOutcome::Drive(t)
}

/// Resolves the live Auto-Drive target from the game world for `mode`.
pub(crate) fn resolve_live_target(
    g: &Game<'_>,
    mode: TargetMode,
    here: Vec3,
    preferred_blip: Option<u32>,
) -> Option<ResolvedTarget> {
    let wp = g.waypoint();
    let need_mission = match mode {
        TargetMode::MissionOnly => true,
        TargetMode::Auto => wp.is_none() && mission_markers_enabled(),
    };
    let mission = if need_mission {
        mission_markers::find_active_mission_marker(g, here, preferred_blip)
    } else {
        None
    };
    resolve_target_pure(mode, mission_markers_enabled(), wp, mission)
}

/// Whether a trip is under way.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Whether `Auto-Drive: Mission Markers` fallback is enabled (default: `true`).
pub fn mission_markers_enabled() -> bool {
    MISSION_MARKERS.load(Ordering::Relaxed)
}

/// Sets `Auto-Drive: Mission Markers` (called from settings/TOML init and menu toggles).
pub fn set_mission_markers(on: bool) {
    MISSION_MARKERS.store(on, Ordering::Relaxed);
}

fn mode_label(m: u8) -> &'static str {
    if m == 1 {
        "Criminal"
    } else {
        "Law-abiding"
    }
}

fn speed_label(i: usize) -> String {
    match SPEEDS_KMH[i] {
        0 => String::from("Road limits"),
        CUSTOM => format!("Custom ({} km/h)", CUSTOM_KMH.load(Ordering::Relaxed)),
        k => format!("{k} km/h"),
    }
}

/// The Auto Drive page.
pub fn page() -> Page {
    let mode = MODE.load(Ordering::Relaxed);
    let speed = usize::from(SPEED.load(Ordering::Relaxed)).min(SPEEDS_KMH.len() - 1);
    Page::new(
        PAGE,
        String::from("Auto Drive"),
        vec![
            Row::action(if active() { "Stop Auto Drive" } else { "Drive to Waypoint / Mission" })
                .id("go")
                .detail(if active() { "ON" } else { "OFF" })
                .description(String::from(
                    "Your character drives you to your map waypoint (or active mission marker when Mission Markers \
                     is On). Double-tap Home within 450 ms to target the active mission marker directly.",
                )),
            Row::action("Drive to Mission Marker")
                .id("go_mission")
                .description(String::from(
                    "Drive straight to the active mission/objective marker right away, ignoring any manual waypoint \
                     (same as double-tapping Home within 450 ms).",
                )),
            Row::toggle(String::from("Auto-Drive: Mission Markers"), mission_markers_enabled())
                .id("mission_markers")
                .description(String::from(
                    "When ON and no manual waypoint is set, Auto Drive automatically targets the active mission \
                     marker and follows it if it moves.",
                )),
            Row::list(String::from("Driving Style"), vec![String::from(mode_label(0)), String::from(mode_label(1))], mode as usize)
                .id("mode")
                .description(String::from(
                    "Law-abiding: stops at red lights and for traffic, keeps its lane. Criminal: ignores lights, weaves \
                     through traffic and overtakes in the oncoming lane.",
                )),
            Row::list(String::from("Speed"), (0..SPEEDS_KMH.len()).map(speed_label).collect(), speed)
                .id("speed")
                .description(String::from("Road limits follows each road's speed limit; the others are the top speed.")),
            Row::int(String::from("Custom Speed (km/h)"), i64::from(CUSTOM_KMH.load(Ordering::Relaxed)), CUSTOM_MIN_KMH, CUSTOM_MAX_KMH, 10)
                .id("custom_kmh")
                .description(String::from("The top speed when Speed is Custom.")),
            Row::toggle(String::from("Custom Smart Auto-Drive"), SMART_MODE.load(Ordering::Relaxed))
                .id("smart_mode")
                .status(Status::Experimental)
                .description(String::from(
                    "Experimental closed-loop steer/throttle/brake controller: shoot, honk, look around, \
                     and seamlessly override steering anytime without RAGE AI locking controls.",
                )),
        ],
    )
    .key("auto_drive")
}

/// A toggle row changed (from the menu, or a remembered value on start).
pub fn toggled(id: &str, on: bool) {
    match id {
        "smart_mode" => SMART_MODE.store(on, Ordering::Relaxed),
        "mission_markers" => set_mission_markers(on),
        _ => {}
    }
}

/// A row on the page was selected.
pub fn selected(g: &Game<'_>, menu: &mut Menu, id: &str) -> Result<()> {
    match id {
        "go" => {
            toggle(g)?;
            refresh(menu);
        }
        "go_mission" => {
            start_mission_marker(g)?;
            refresh(menu);
        }
        _ => {}
    }
    Ok(())
}

/// A value row changed (from the menu, or a remembered value on start).
pub fn changed(id: &str, value: RowValue) {
    match (id, value) {
        ("mode", RowValue::List(i)) => MODE.store(u8::from(i == 1), Ordering::Relaxed),
        ("speed", RowValue::List(i)) => SPEED.store(i.min(SPEEDS_KMH.len() - 1) as u8, Ordering::Relaxed),
        ("custom_kmh", RowValue::Int(k)) => CUSTOM_KMH.store(k.clamp(CUSTOM_MIN_KMH, CUSTOM_MAX_KMH) as u32, Ordering::Relaxed),
        _ => {}
    }
}

/// Shows the current state on the page if it is the one open.
pub fn refresh(menu: &mut Menu) {
    if let Some(p) = menu.page_mut() {
        if p.id == PAGE {
            p.set_rows(page().rows);
        }
    }
}

/// Handles a press of the Auto-Drive hotkey (`Home` by default), distinguishing single-tap
/// (`StartAuto` / `Stop`) from double-tap within `450 ms` (`ForceMission`).
pub fn on_hotkey(g: &Game<'_>) -> Result<()> {
    let prev_raw = LAST_HOTKEY_MS.load(Ordering::Relaxed);
    let mut detector = HotkeyDetector {
        last_press_ms: (prev_raw != NO_PRESS).then_some(prev_raw),
    };
    let action = detector.on_press(g.now_ms(), active());
    LAST_HOTKEY_MS.store(detector.last_press_ms.unwrap_or(NO_PRESS), Ordering::Relaxed);

    match action {
        HotkeyAction::Stop => {
            ACTIVE.store(false, Ordering::Relaxed);
            Ok(())
        }
        HotkeyAction::StartAuto => start(g, TargetMode::Auto),
        HotkeyAction::ForceMission => start_mission_marker(g),
    }
}

/// Starts a trip in `TargetMode::Auto`, or ends the one under way.
pub fn toggle(g: &Game<'_>) -> Result<()> {
    if ACTIVE.swap(false, Ordering::Relaxed) {
        // The trip's own task sees it and hands the car back.
        return Ok(());
    }
    start(g, TargetMode::Auto)
}

/// Explicitly starts (or switches) Auto-Drive to the active mission marker right away.
pub fn start_mission_marker(g: &Game<'_>) -> Result<()> {
    match start(g, TargetMode::MissionOnly) {
        Ok(()) => Ok(()),
        Err(e) => {
            // If Tap 1 had just started a waypoint trip right before double-tap, cancel it cleanly
            // rather than silently continuing to the wrong destination when no mission marker exists.
            ACTIVE.store(false, Ordering::Relaxed);
            Err(e)
        }
    }
}

fn start(g: &Game<'_>, mode: TargetMode) -> Result<()> {
    let me = g.player()?;
    let car = me.vehicle()?.ok_or(Error::Refused("get in a vehicle first"))?;
    if car.driver()?.is_none_or(|d| d.address() != me.address()) {
        return Err(Error::Refused("take the driver's seat first"));
    }
    let here = car.position().unwrap_or(Vec3::ZERO);
    let initial = match resolve_live_target(g, mode, here, None) {
        Some(t) => t,
        None => {
            return Err(Error::Refused(match mode {
                TargetMode::MissionOnly => "no active mission marker found",
                TargetMode::Auto if mission_markers_enabled() => "set a waypoint or start a mission first",
                TargetMode::Auto => "set a waypoint on the map first",
            }));
        }
    };
    let smart = SMART_MODE.load(Ordering::Relaxed);
    if smart && !crate::smart_autodrive::available() {
        return Err(Error::Refused("Custom Smart Auto-Drive unavailable on this game build"));
    }

    let gen = TRIP_GEN.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    ACTIVE.store(true, Ordering::Relaxed);
    let speed_str = speed_label(usize::from(SPEED.load(Ordering::Relaxed)).min(SPEEDS_KMH.len() - 1));
    if smart {
        let notice = match initial.kind {
            TargetKind::MissionMarker => format!(
                "Smart Auto-Drive: heading to mission marker ({speed_str}). Shoot, honk & steer freely; brake or press Home to stop."
            ),
            TargetKind::Waypoint => format!(
                "Smart Auto-Drive (EXP): {speed_str}. Shoot, honk & steer freely; brake or press Home to stop."
            ),
        };
        let _ = g.notify(&notice);
        let mut trip = crate::smart_autodrive::SmartTrip::new(gen, mode, initial);
        g.every(crate::smart_autodrive::SMART_TICK_MS, move |g| {
            let max_mps = DriveConfig::current().top_speed().0 / 3.6;
            let keep = trip.tick(g, &ACTIVE, &TRIP_GEN, ARRIVE_M, max_mps, road_node_with_heading);
            Ok(if keep { Flow::Continue } else { Flow::Stop })
        });
    } else {
        let notice = match initial.kind {
            TargetKind::MissionMarker => format!(
                "Auto-Drive: heading to mission marker ({} at {}). Steer or brake to take over.",
                mode_label(MODE.load(Ordering::Relaxed)),
                speed_str
            ),
            TargetKind::Waypoint => format!(
                "Auto Drive: {} at {}. Steer or brake to take over.",
                mode_label(MODE.load(Ordering::Relaxed)),
                speed_str
            ),
        };
        let _ = g.notify(&notice);
        let mut trip = Trip::new(gen, mode, initial);
        g.every(TICK_MS, move |g| Ok(if trip.tick(g) { Flow::Continue } else { Flow::Stop }));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DriveConfig {
    mode: u8,
    speed_idx: u8,
    custom_kmh: u32,
}

impl DriveConfig {
    fn current() -> Self {
        Self {
            mode: MODE.load(Ordering::Relaxed),
            speed_idx: (usize::from(SPEED.load(Ordering::Relaxed)).min(SPEEDS_KMH.len() - 1)) as u8,
            custom_kmh: CUSTOM_KMH.load(Ordering::Relaxed),
        }
    }

    fn top_speed(self) -> (f32, bool) {
        match SPEEDS_KMH[usize::from(self.speed_idx).min(SPEEDS_KMH.len() - 1)] {
            0 => (ROAD_LIMIT_CAP_KMH, true),
            CUSTOM => (self.custom_kmh as f32, false),
            k => (k as f32, false),
        }
    }

    fn base_style(self) -> u32 {
        let mut style = if self.mode == 1 { STYLE_CRIMINAL } else { STYLE_LAW };
        if self.top_speed().1 {
            style |= STYLE_ROAD_SPEED;
        }
        style
    }

    fn stuck_ticks(self) -> u32 {
        if self.mode == 1 {
            STUCK_TICKS_CRIMINAL
        } else {
            STUCK_TICKS_LAW
        }
    }

    fn aggressiveness(self) -> f32 {
        if self.mode == 1 {
            AGGRESSIVENESS_CRIMINAL
        } else {
            AGGRESSIVENESS_LAW
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DriveAction {
    None,
    /// Issue immediately (first tick, target moved, style/speed changed, genuinely wedged, or
    /// clearing temporary unstuck flags once moving freely again).
    Issue {
        style: u32,
        stuck: bool,
        refresh_skill: bool,
    },
    /// Periodic check while moving: only re-issue if the resolved road node shifted meaningfully.
    CheckNodeShift {
        style: u32,
    },
}

struct Trip {
    gen: u32,
    target_mode: TargetMode,
    last_kind: TargetKind,
    tracked_blip: Option<u32>,
    car: Option<ScriptHandle>,
    ordered: Option<Vec3>,
    target: Option<(f32, f32)>,
    config: Option<DriveConfig>,
    unstuck_from: Option<Vec3>,
    still: u32,
    ticks: u32,
}

impl Default for Trip {
    fn default() -> Self {
        Self {
            gen: 0,
            target_mode: TargetMode::Auto,
            last_kind: TargetKind::Waypoint,
            tracked_blip: None,
            car: None,
            ordered: None,
            target: None,
            config: None,
            unstuck_from: None,
            still: 0,
            ticks: 0,
        }
    }
}

impl Trip {
    fn new(gen: u32, target_mode: TargetMode, initial: ResolvedTarget) -> Self {
        Self {
            gen,
            target_mode,
            last_kind: initial.kind,
            tracked_blip: initial.blip_id,
            ..Self::default()
        }
    }

    /// Pure scheduling decision for one tick (separated from native calls so it can be unit-tested).
    fn plan_tick(&mut self, here: Vec3, speed: f32, waypoint: (f32, f32), cfg: DriveConfig) -> DriveAction {
        let moving = speed >= STUCK_SPEED;
        self.still = if moving { 0 } else { self.still + 1 };

        let initial = self.ordered.is_none();
        let waypoint_moved =
            self.target.is_none_or(|(x, y)| (x - waypoint.0).abs() > 1.0 || (y - waypoint.1).abs() > 1.0);
        let config_changed = self.config != Some(cfg);
        let stuck = self.still >= cfg.stuck_ticks();
        let unstuck_cleared = moving
            && self
                .unstuck_from
                .is_some_and(|p| flat(here.x, here.y, p.x, p.y) >= UNSTUCK_CLEAR_M);

        let base = cfg.base_style();

        if initial || waypoint_moved || config_changed {
            self.still = 0;
            self.unstuck_from = None;
            return DriveAction::Issue {
                style: base,
                stuck: false,
                refresh_skill: initial || config_changed,
            };
        }

        if unstuck_cleared {
            self.unstuck_from = None;
            return DriveAction::Issue {
                style: base,
                stuck: false,
                refresh_skill: false,
            };
        }

        if stuck {
            self.still = 0;
            self.unstuck_from = Some(here);
            return DriveAction::Issue {
                style: base | STYLE_UNSTUCK,
                stuck: true,
                refresh_skill: false,
            };
        }

        // Only refine a far target's road node while the vehicle is actually moving — never while
        // stopped at a red light or in a traffic queue, where re-issuing TASK_VEHICLE_DRIVE_TO_COORD
        // resets the vehicle's junction path node and causes it to reverse when the light turns green.
        if moving && self.ticks % REORDER_TICKS == 0 {
            return DriveAction::CheckNodeShift { style: base };
        }

        DriveAction::None
    }

    fn should_reissue_for_node(&self, resolved: Vec3) -> bool {
        self.ordered
            .is_none_or(|prev| flat(prev.x, prev.y, resolved.x, resolved.y) > REPLAN_NODE_SHIFT_M)
    }

    /// One check; `false` once the trip is over (the car is handed back then).
    fn tick(&mut self, g: &Game<'_>) -> bool {
        // If a newer trip superseded us (e.g. double-tap Home), exit silently without touching
        // ACTIVE or clearing the replacement trip's driving task.
        if TRIP_GEN.load(Ordering::Relaxed) != self.gen {
            return false;
        }
        self.ticks += 1;
        let Ok(me) = g.player() else { return self.end(g, None, None) };
        let car = match me.vehicle() {
            Ok(Some(c)) if c.driver().ok().flatten().is_some_and(|d| d.address() == me.address()) => c,
            _ => return self.end(g, Some(&me), Some("Auto Drive off: you left the driver's seat.")),
        };
        if !ACTIVE.load(Ordering::Relaxed) {
            return self.end(g, Some(&me), Some("Auto Drive off."));
        }
        let handle = car.handle().ok();
        if self.car.is_some() && self.car != handle {
            return self.end(g, Some(&me), Some("Auto Drive off: you changed vehicles."));
        }
        self.car = handle;
        // Any real steering or braking is the player taking the wheel back (the first checks are
        // skipped: the key or menu press that started the trip may still be held).
        if self.ticks > 2 {
            let steer = controls::value(g, STEER).abs();
            let brake = controls::value(g, BRAKE).max(controls::value(g, HANDBRAKE));
            if steer > TAKEOVER || brake > TAKEOVER {
                return self.end(g, Some(&me), Some("Auto Drive off: you took the wheel."));
            }
        }
        let Ok(here) = car.position() else { return true };
        let live_target = resolve_live_target(g, self.target_mode, here, self.tracked_blip);
        let resolved = match evaluate_target_tick(here, live_target, self.last_kind, ARRIVE_M) {
            TargetTickOutcome::Lost(TargetKind::MissionMarker) => {
                return self.end(g, Some(&me), Some("Auto Drive off: the mission marker is no longer active."));
            }
            TargetTickOutcome::Lost(TargetKind::Waypoint) => {
                return self.end(g, Some(&me), Some("Auto Drive off: the waypoint was removed."));
            }
            TargetTickOutcome::Arrived(TargetKind::MissionMarker) => {
                let _ = brake(g, &me, &car);
                return self.end(g, None, Some("Auto Drive: arrived at mission marker."));
            }
            TargetTickOutcome::Arrived(TargetKind::Waypoint) => {
                let _ = brake(g, &me, &car);
                return self.end(g, None, Some("Auto Drive: you have arrived."));
            }
            TargetTickOutcome::Drive(t) => t,
        };
        self.last_kind = resolved.kind;
        self.tracked_blip = resolved.blip_id;
        let (wx, wy) = (resolved.x, resolved.y);
        let to_go = flat(here.x, here.y, wx, wy);
        let speed = car.speed().unwrap_or(0.0);
        let cfg = DriveConfig::current();
        let action = self.plan_tick(here, speed, (wx, wy), cfg);
        let (style, stuck, refresh_skill, to) = match action {
            DriveAction::None => return true,
            DriveAction::Issue { style, stuck, refresh_skill } => {
                let t = Vec3::new(wx, wy, ground(wx, wy, here.z));
                let to = road_node(g, t).unwrap_or(t);
                (style, stuck, refresh_skill, to)
            }
            DriveAction::CheckNodeShift { style } => {
                let t = Vec3::new(wx, wy, ground(wx, wy, here.z));
                let to = road_node(g, t).unwrap_or(t);
                if !self.should_reissue_for_node(to) {
                    return true;
                }
                (style, false, false, to)
            }
        };

        let (kmh, _) = cfg.top_speed();
        if refresh_skill {
            driver_skill(g, &me, cfg.aggressiveness());
        }
        if drive(g, &me, &car, to, kmh / 3.6, style).is_none() {
            return self.end(g, Some(&me), Some("Auto Drive off: the game refused the drive."));
        }
        let target_label = match resolved.kind {
            TargetKind::Waypoint => "waypoint",
            TargetKind::MissionMarker => "mission marker",
        };
        if self.ordered.is_none() {
            viper::log!(
                "auto drive: from ({:.0}, {:.0}) to the {target_label} ({wx:.0}, {wy:.0}), {to_go:.0} m, style {style:#x}, {kmh:.0} km/h",
                here.x,
                here.y
            );
        }
        viper::log!(
            "auto drive: drive to {target_label} ({:.0}, {:.0}, {:.0}), {:.0} m to go{}",
            to.x,
            to.y,
            to.z,
            to_go,
            if stuck { " (stuck: around obstacles)" } else { "" }
        );
        self.ordered = Some(to);
        self.target = Some((wx, wy));
        self.config = Some(cfg);
        true
    }

    fn end(&mut self, g: &Game<'_>, me: Option<&Ped<'_>>, msg: Option<&str>) -> bool {
        if TRIP_GEN.load(Ordering::Relaxed) == self.gen {
            ACTIVE.store(false, Ordering::Relaxed);
        }
        if let Some(me) = me {
            clear_tasks(g, me);
        }
        if let Some(m) = msg {
            let _ = g.notify(m);
            viper::log!("{m}");
        }
        false
    }
}

fn call(g: &Game<'_>, hash: u64, a: &Args, results: u32) -> Option<viper::commands::Results> {
    // SAFETY: every caller builds `a` exactly as the command table lists the command's arguments.
    unsafe { g.call_by_hash(hash, a, results) }
}

/// The player drives `car` to `at` along the roads.
fn drive(g: &Game<'_>, me: &Ped<'_>, car: &Vehicle<'_>, at: Vec3, speed: f32, style: u32) -> Option<()> {
    let mut a = Args::new();
    // (ped, vehicle, vec3, f32 speed, i32, u64 model, u32 style, f32 stop range, f32 straight-line distance)
    a.handle(me.handle().ok()?)
        .handle(car.handle().ok()?)
        .vec3(at)
        .f32(speed)
        .i32(1)
        .u64(car.model().ok()?.hash())
        .u32(style)
        .f32(8.0)
        .f32(10.0);
    call(g, TASK_VEHICLE_DRIVE_TO_COORD, &a, 0).map(|_| ())
}

/// The best driving the game's AI has, so the player's own character drives well.
/// Applied before `TASK_VEHICLE_DRIVE_TO_COORD` so the new task initializes with the intended
/// speed multiplier and following-distance headway from frame 0.
fn driver_skill(g: &Game<'_>, me: &Ped<'_>, aggressiveness: f32) {
    let Ok(h) = me.handle() else { return };
    let mut a = Args::new();
    a.handle(h).f32(1.0);
    let _ = call(g, SET_DRIVER_ABILITY, &a, 0);
    let mut b = Args::new();
    b.handle(h).f32(aggressiveness);
    let _ = call(g, SET_DRIVER_AGGRESSIVENESS, &b, 0);
}

/// Brakes to a stop (the car stays with the player).
fn brake(g: &Game<'_>, me: &Ped<'_>, car: &Vehicle<'_>) -> Option<()> {
    let mut a = Args::new();
    a.handle(me.handle().ok()?).handle(car.handle().ok()?).i32(1).i32(2500);
    call(g, TASK_VEHICLE_TEMP_ACTION, &a, 0).map(|_| ())
}

/// Ends the driving task; the player keeps the car and the wheel.
fn clear_tasks(g: &Game<'_>, me: &Ped<'_>) {
    let Ok(h) = me.handle() else { return };
    let mut a = Args::new();
    a.handle(h).bool(false);
    let _ = call(g, CLEAR_PED_TASKS, &a, 0);
}

/// The road node closest to `at` (any road) plus its road heading (radians), if loaded.
pub(crate) fn road_node_with_heading(g: &Game<'_>, at: Vec3) -> Option<(Vec3, f32)> {
    #[repr(C, align(16))]
    struct Out([f32; 4]);
    let mut pos = Out([0.0; 4]);
    let mut heading_deg = 0f32;
    let mut a = Args::new();
    a.vec3(at).ptr(&mut pos as *mut Out).ptr(&mut heading_deg as *mut f32).i32(1).f32(3.0).bool(false);
    let ok = call(g, GET_CLOSEST_VEHICLE_NODE_WITH_HEADING, &a, 1)?.bool();
    let p = Vec3::new(pos.0[0], pos.0[1], pos.0[2]);
    let rad = heading_deg.to_radians();
    (ok && p.is_finite() && rad.is_finite() && (p.x != 0.0 || p.y != 0.0)).then_some((p, rad))
}

/// The road node closest to `at` (any road), if the game has the area's roads loaded.
fn road_node(g: &Game<'_>, at: Vec3) -> Option<Vec3> {
    road_node_with_heading(g, at).map(|(p, _)| p)
}

/// The distance on the map (x, y) between two points.
fn flat(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    Vec3::new(ax, ay, 0.0).distance(Vec3::new(bx, by, 0.0))
}

fn ground(x: f32, y: f32, near_z: f32) -> f32 {
    engine::ground_z(Vec3::new(x, y, near_z + 40.0)).unwrap_or(near_z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn law_cfg() -> DriveConfig {
        DriveConfig { mode: 0, speed_idx: 0, custom_kmh: 100 }
    }

    fn criminal_cfg() -> DriveConfig {
        DriveConfig { mode: 1, speed_idx: 2, custom_kmh: 100 }
    }

    fn start_trip(cfg: DriveConfig) -> Trip {
        let mut trip = Trip::default();
        trip.ticks = 1;
        let here = Vec3::new(0.0, 0.0, 10.0);
        let wp = (500.0, 500.0);
        let action = trip.plan_tick(here, 0.0, wp, cfg);
        assert_eq!(
            action,
            DriveAction::Issue {
                style: cfg.base_style(),
                stuck: false,
                refresh_skill: true,
            }
        );
        trip.ordered = Some(Vec3::new(500.0, 500.0, 10.0));
        trip.target = Some(wp);
        trip.config = Some(cfg);
        trip
    }

    #[test]
    fn law_style_flags_exact() {
        // GTA V DRIVINGMODE_STOPFORCARS_STRICT | DF_SteerAroundObjects | DF_UseStringPullingAtJunctions:
        // StopForCars | StopForPeds | SteerAroundObjects | StopAtLights | UseShortCutLinks | StringPulling.
        assert_eq!(STYLE_LAW, 1 | 2 | 32 | 128 | 262_144 | 33_554_432);
        // Must NOT set SwerveAroundAllVehicles (0x4), SteerAroundStationaryVehicles (0x8),
        // GoOffRoadWhenAvoiding (0x100), DriveIntoOncomingTraffic (0x200), DriveInReverse (0x400),
        // or ChangeLanesAroundObstructions (0x80000) — those trigger reversing/overtaking at lights.
        assert_eq!(STYLE_LAW & (0x4 | 0x8 | 0x100 | 0x200 | 0x400 | 0x80000), 0);
        assert_ne!(STYLE_LAW & 0x80, 0, "DF_StopAtLights must be set");
        assert_ne!(STYLE_LAW & 0x0200_0000, 0, "DF_UseStringPullingAtJunctions must be set for smooth turns");
        assert_eq!(STYLE_CRIMINAL & 0x80, 0, "Criminal mode must not stop at lights");
    }

    #[test]
    fn red_light_wait_never_reissues_or_applies_unstuck() {
        let cfg = law_cfg();
        let mut trip = start_trip(cfg);
        let at_light = Vec3::new(100.0, 100.0, 10.0);
        let wp = (500.0, 500.0);

        for _ in 0..90 {
            trip.ticks += 1;
            let action = trip.plan_tick(at_light, 0.0, wp, cfg);
            assert_eq!(
                action,
                DriveAction::None,
                "must never re-issue drive task or apply STYLE_UNSTUCK while waiting at a red light (tick={}, still={})",
                trip.ticks,
                trip.still
            );
        }

        trip.ticks += 1;
        let action = trip.plan_tick(Vec3::new(105.0, 100.0, 10.0), 5.0, wp, cfg);
        assert_eq!(action, DriveAction::None);
        assert_eq!(trip.still, 0);
    }

    #[test]
    fn criminal_mode_unstucks_after_8s() {
        let cfg = criminal_cfg();
        let mut trip = start_trip(cfg);
        let wedged = Vec3::new(50.0, 50.0, 10.0);
        let wp = (500.0, 500.0);

        for _ in 0..(STUCK_TICKS_CRIMINAL - 1) {
            trip.ticks += 1;
            assert_eq!(trip.plan_tick(wedged, 0.0, wp, cfg), DriveAction::None);
        }
        trip.ticks += 1;
        assert_eq!(
            trip.plan_tick(wedged, 0.0, wp, cfg),
            DriveAction::Issue {
                style: cfg.base_style() | STYLE_UNSTUCK,
                stuck: true,
                refresh_skill: false,
            }
        );
    }

    #[test]
    fn law_mode_unstucks_after_60s_and_restores_clean_style_once_free() {
        let cfg = law_cfg();
        let mut trip = start_trip(cfg);
        let wedged = Vec3::new(50.0, 50.0, 10.0);
        let wp = (500.0, 500.0);

        for _ in 0..(STUCK_TICKS_LAW - 1) {
            trip.ticks += 1;
            assert_eq!(trip.plan_tick(wedged, 0.0, wp, cfg), DriveAction::None);
        }
        trip.ticks += 1;
        assert_eq!(
            trip.plan_tick(wedged, 0.0, wp, cfg),
            DriveAction::Issue {
                style: cfg.base_style() | STYLE_UNSTUCK,
                stuck: true,
                refresh_skill: false,
            }
        );

        trip.ticks += 1;
        assert_eq!(trip.plan_tick(Vec3::new(55.0, 50.0, 10.0), 6.0, wp, cfg), DriveAction::None);

        trip.ticks += 1;
        assert_eq!(trip.plan_tick(Vec3::new(70.0, 50.0, 10.0), 0.0, wp, cfg), DriveAction::None);

        trip.ticks += 1;
        assert_eq!(
            trip.plan_tick(Vec3::new(70.0, 50.0, 10.0), 8.0, wp, cfg),
            DriveAction::Issue {
                style: cfg.base_style(),
                stuck: false,
                refresh_skill: false,
            }
        );
        assert!(trip.unstuck_from.is_none());
    }

    #[test]
    fn periodic_replan_only_when_moving_and_node_shifted() {
        let cfg = law_cfg();
        let mut trip = start_trip(cfg);
        let wp = (500.0, 500.0);

        trip.ticks = REORDER_TICKS;
        assert_eq!(trip.plan_tick(Vec3::new(100.0, 100.0, 10.0), 0.0, wp, cfg), DriveAction::None);

        trip.ticks = REORDER_TICKS * 2;
        assert_eq!(
            trip.plan_tick(Vec3::new(120.0, 100.0, 10.0), 12.0, wp, cfg),
            DriveAction::CheckNodeShift { style: cfg.base_style() }
        );
        assert!(!trip.should_reissue_for_node(Vec3::new(502.0, 501.0, 10.0)));
        assert!(trip.should_reissue_for_node(Vec3::new(520.0, 500.0, 10.0)));
    }

    #[test]
    fn config_or_waypoint_change_reissues_cleanly() {
        let cfg = law_cfg();
        let mut trip = start_trip(cfg);
        let here = Vec3::new(100.0, 100.0, 10.0);
        let wp = (500.0, 500.0);

        let crim = criminal_cfg();
        trip.ticks += 1;
        assert_eq!(
            trip.plan_tick(here, 0.0, wp, crim),
            DriveAction::Issue {
                style: crim.base_style(),
                stuck: false,
                refresh_skill: true,
            }
        );
        trip.config = Some(crim);

        trip.ticks += 1;
        assert_eq!(
            trip.plan_tick(here, 10.0, (800.0, 900.0), crim),
            DriveAction::Issue {
                style: crim.base_style(),
                stuck: false,
                refresh_skill: false,
            }
        );
    }

    #[test]
    fn law_aggressiveness_is_strict_law_band_and_cap_is_balanced() {
        let law = law_cfg();
        let crim = criminal_cfg();
        assert!(law.aggressiveness() > 0.0 && law.aggressiveness() <= 0.3);
        assert_eq!(crim.aggressiveness(), 1.0);
        let (cap_kmh, road_flag) = law.top_speed();
        assert!(road_flag);
        assert!((100.0..=115.0).contains(&cap_kmh));
    }

    #[test]
    fn hotkey_single_tap_vs_double_tap_450ms_window() {
        let mut det = HotkeyDetector::default();

        // Single-tap from idle -> StartAuto.
        assert_eq!(det.on_press(1000, false), HotkeyAction::StartAuto);
        // Tap 2 within 450 ms (exact boundary) -> ForceMission (even though Tap 1 made it active!).
        assert_eq!(det.on_press(1450, true), HotkeyAction::ForceMission);
        // Double-tap was consumed: immediate 3rd tap acts as fresh single-tap Stop.
        assert_eq!(det.on_press(1600, true), HotkeyAction::Stop);

        // Fresh double-tap while already driving to a waypoint (Tap 1 stops, Tap 2 <= 450 ms forces mission).
        let mut det2 = HotkeyDetector::default();
        assert_eq!(det2.on_press(10_000, true), HotkeyAction::Stop);
        assert_eq!(det2.on_press(10_250, false), HotkeyAction::ForceMission);

        // Outside 450 ms (451 ms) -> normal single-tap, NOT double-tap.
        let mut det3 = HotkeyDetector::default();
        assert_eq!(det3.on_press(2000, false), HotkeyAction::StartAuto);
        assert_eq!(det3.on_press(2451, true), HotkeyAction::Stop);
    }

    #[test]
    fn target_resolution_respects_waypoint_mission_toggle_and_mission_only_mode() {
        let mission = MissionMarker {
            id: 77,
            pos: Vec3::new(900.0, -400.0, 12.0),
            priority: 74,
            has_gps_route: true,
            dist_m: 984.0,
        };
        let wp = Some((100.0, 200.0));

        // Auto mode with manual waypoint -> prefers manual purple waypoint.
        assert_eq!(
            resolve_target_pure(TargetMode::Auto, true, wp, Some(mission)),
            Some(ResolvedTarget { x: 100.0, y: 200.0, kind: TargetKind::Waypoint, blip_id: None })
        );

        // Auto mode without manual waypoint + Mission Markers ON -> falls back to mission marker.
        assert_eq!(
            resolve_target_pure(TargetMode::Auto, true, None, Some(mission)),
            Some(ResolvedTarget { x: 900.0, y: -400.0, kind: TargetKind::MissionMarker, blip_id: Some(77) })
        );

        // Auto mode without manual waypoint + Mission Markers OFF -> None.
        assert_eq!(resolve_target_pure(TargetMode::Auto, false, None, Some(mission)), None);

        // MissionOnly (double-tap Home) ignores manual waypoint AND works even if auto-fallback toggle is OFF.
        assert_eq!(
            resolve_target_pure(TargetMode::MissionOnly, false, wp, Some(mission)),
            Some(ResolvedTarget { x: 900.0, y: -400.0, kind: TargetKind::MissionMarker, blip_id: Some(77) })
        );
        assert_eq!(resolve_target_pure(TargetMode::MissionOnly, true, wp, None), None);
    }

    #[test]
    fn arrival_and_target_removed_handling() {
        let mission_target = ResolvedTarget {
            x: 500.0,
            y: 500.0,
            kind: TargetKind::MissionMarker,
            blip_id: Some(42),
        };
        let wp_target = ResolvedTarget {
            x: 500.0,
            y: 500.0,
            kind: TargetKind::Waypoint,
            blip_id: None,
        };

        // Far away -> Drive.
        assert_eq!(
            evaluate_target_tick(Vec3::new(0.0, 0.0, 0.0), Some(mission_target), TargetKind::MissionMarker, ARRIVE_M),
            TargetTickOutcome::Drive(mission_target)
        );
        // Within ARRIVE_M -> Arrived with matching TargetKind.
        assert_eq!(
            evaluate_target_tick(Vec3::new(490.0, 490.0, 0.0), Some(mission_target), TargetKind::MissionMarker, ARRIVE_M),
            TargetTickOutcome::Arrived(TargetKind::MissionMarker)
        );
        assert_eq!(
            evaluate_target_tick(Vec3::new(500.0, 480.0, 0.0), Some(wp_target), TargetKind::Waypoint, ARRIVE_M),
            TargetTickOutcome::Arrived(TargetKind::Waypoint)
        );
        // Target disappeared mid-drive -> Lost preserves last_kind for accurate notification.
        assert_eq!(
            evaluate_target_tick(Vec3::new(100.0, 100.0, 0.0), None, TargetKind::MissionMarker, ARRIVE_M),
            TargetTickOutcome::Lost(TargetKind::MissionMarker)
        );
        assert_eq!(
            evaluate_target_tick(Vec3::new(100.0, 100.0, 0.0), None, TargetKind::Waypoint, ARRIVE_M),
            TargetTickOutcome::Lost(TargetKind::Waypoint)
        );
    }
}
