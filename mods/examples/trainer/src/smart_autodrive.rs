//! Experimental Custom Smart Auto-Drive: closed-loop steering, throttle, and brake controller
//! driven via GTA VI's `VehicleControlComponent` (`GetVehicleControlComponent` +
//! `VehicleControl_SetChannel`), without issuing `TASK_VEHICLE_DRIVE_TO_COORD` on the player ped.
//!
//! Because no AI driving task owns the player ped, the player can aim & shoot (drive-by), honk
//! the horn, look around freely, and seamlessly override steering at any moment.

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};

use viper::__private::rt::layout::game::entity;
use viper::__private::rt::math;
use viper::controls::{self, Control};
use viper::hooks::game_base;
use viper::{Game, ScriptHandle, Vec3, Vehicle};

use crate::autodrive::{
    evaluate_target_tick, resolve_live_target, ResolvedTarget, TargetKind, TargetMode, TargetTickOutcome,
};

/// Controller tick interval (ms) — 20 Hz closed-loop control.
pub const SMART_TICK_MS: u64 = 50;
/// Channel TTL (ms) passed to `VehicleControl_SetChannel` — spans >2 ticks so control never drops
/// between ticks, yet releases almost immediately when stopped or overridden.
const CHANNEL_TTL_MS: i32 = 120;
/// Hard brake / handbrake threshold to disengage Smart Auto-Drive.
const BRAKE_TAKEOVER: f32 = 0.45;
/// Steering threshold above which we yield `KEY_STEER` to the player for seamless live override.
const STEER_OVERRIDE: f32 = 0.15;
/// Right-hand lane offset (metres) applied to snapped road nodes.
const LANE_OFFSET_M: f32 = 1.8;

const STEER: Control = Control::named("INPUT_VEH_MOVE_LR");
const BRAKE: Control = Control::named("INPUT_VEH_BRAKE");
const HANDBRAKE: Control = Control::named("INPUT_VEH_HANDBRAKE");

// Verified GTA VI 1.0.2.1 `VehicleControlComponent` (ECS comp 12) RVAs, signatures & channel keys
// (same verified sites used by VIper Multiplayer & Manual Transmission).
const GET_CTRL_RVA: u32 = 0x04EC_2D10;
const GET_CTRL_SIG: &[u8] = &[
    0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D,
    0x00, 0x00, 0x04, 0x00, 0x75, 0x3A, 0x81, 0xE1,
];
const SET_CHAN_RVA: u32 = 0x0529_9A50;
const SET_CHAN_SIG: &[u8] = &[
    0x48, 0x83, 0xEC, 0x38, 0x8B, 0x44, 0x24, 0x60,
    0x4D, 0x8B, 0x10, 0x4C, 0x8D, 0x44, 0x24, 0x30,
];
const KEY_THROTTLE: u64 = 0xEA01_51DC_0000_0000;
const KEY_BRAKE: u64 = 0x0E83_633C_0000_0000;
const KEY_STEER: u64 = 0x74D5_E091_0000_0000;

/// Cached signature-check state: 0 = uninit, 1 = verified OK, 2 = mismatch/unavailable.
static CTRL_SIG_STATE: AtomicU8 = AtomicU8::new(0);

#[inline]
fn plausible(ptr: usize) -> bool {
    ptr >= 0x10000 && ptr < 0x0000_7FFF_FFFF_0000
}

#[cfg(not(test))]
unsafe fn sig_matches(base: usize, rva: u32, sig: &[u8]) -> bool {
    let addr = base.wrapping_add(rva as usize);
    if !plausible(addr) {
        return false;
    }
    let slice = core::slice::from_raw_parts(addr as *const u8, sig.len());
    slice == sig
}

/// Returns `true` if `GetVehicleControlComponent` and `VehicleControl_SetChannel` match this build.
pub fn available() -> bool {
    #[cfg(test)]
    {
        false
    }
    #[cfg(not(test))]
    {
        match CTRL_SIG_STATE.load(Ordering::Relaxed) {
            1 => true,
            2 => false,
            _ => {
                let base = game_base();
                let ok = plausible(base)
                    && unsafe {
                        sig_matches(base, GET_CTRL_RVA, GET_CTRL_SIG)
                            && sig_matches(base, SET_CHAN_RVA, SET_CHAN_SIG)
                    };
                CTRL_SIG_STATE.store(if ok { 1 } else { 2 }, Ordering::Relaxed);
                ok
            }
        }
    }
}

/// Writes throttle, brake, and optional steer into `VehicleControlComponent` for `veh_addr`.
#[cfg(not(test))]
fn write_channels(veh_addr: usize, throttle: f32, brake: f32, steer: Option<f32>, ttl_ms: i32) -> bool {
    if !available() || !plausible(veh_addr) {
        return false;
    }
    let base = game_base();
    unsafe {
        let ecs_id = core::ptr::read_unaligned((veh_addr + entity::ID) as *const u32);
        let get_ctrl: extern "C" fn(u32) -> usize =
            core::mem::transmute(base.wrapping_add(GET_CTRL_RVA as usize));
        let ctrl = get_ctrl(ecs_id);
        if !plausible(ctrl) {
            return false;
        }
        let set_chan: extern "C" fn(usize, u64, *const [u32; 2], i32, i32) -> i64 =
            core::mem::transmute(base.wrapping_add(SET_CHAN_RVA as usize));
        let write_f = |key: u64, val: f32| {
            let pair = [val.to_bits(), 0u32];
            set_chan(ctrl, key, &pair, 1, ttl_ms);
        };
        write_f(KEY_THROTTLE, throttle.clamp(0.0, 1.0));
        write_f(KEY_BRAKE, brake.clamp(0.0, 1.0));
        if let Some(s) = steer {
            write_f(KEY_STEER, s.clamp(-1.0, 1.0));
        }
        true
    }
}

#[cfg(test)]
fn write_channels(_veh_addr: usize, _throttle: f32, _brake: f32, _steer: Option<f32>, _ttl_ms: i32) -> bool {
    let _ = (GET_CTRL_RVA, GET_CTRL_SIG, SET_CHAN_RVA, SET_CHAN_SIG, KEY_THROTTLE, KEY_BRAKE, KEY_STEER, entity::ID, game_base);
    false
}

/// Nearest vehicle or pedestrian detected ahead in our lane corridor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObstacleAhead {
    pub dist_m: f32,
    pub lateral_m: f32,
    pub speed_mps: f32,
    pub is_ped: bool,
}

/// Output of one closed-loop control step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmartCommand {
    /// `None` when the player is manually steering (seamless live override).
    pub steer: Option<f32>,
    pub throttle: f32,
    pub brake: f32,
}

/// Pure closed-loop steering + speed-adaptive cornering + obstacle-avoidance controller.
#[derive(Default, Debug)]
pub struct SmartController {
    prev_err: f32,
    prev_steer: f32,
}

impl SmartController {
    /// Picks the best lookahead target point: prefers an aligned road node (with right-hand lane
    /// offset) over a raw straight-line waypoint vector.
    pub fn pick_target(
        here: Vec3,
        waypoint: (f32, f32),
        road_node: Option<(Vec3, f32)>,
        lookahead_m: f32,
    ) -> Vec3 {
        let wp = Vec3::new(waypoint.0, waypoint.1, here.z);
        let to_wp = Vec3::new(wp.x - here.x, wp.y - here.y, 0.0);
        let wp_dist = to_wp.length();
        if wp_dist < 1.0 {
            return wp;
        }
        let dir_wp = to_wp * (1.0 / wp_dist);
        if let Some((node, road_heading)) = road_node {
            let to_node = Vec3::new(node.x - here.x, node.y - here.y, 0.0);
            let node_dist = to_node.length();
            if node_dist > 3.0 && node_dist <= lookahead_m * 1.45 {
                let dir_node = to_node * (1.0 / node_dist);
                // Accept the snapped road node if it progresses toward the waypoint.
                if dir_node.dot(dir_wp) > -0.15 {
                    // Align road heading with our direction of travel before applying right-hand lane offset.
                    let road_fwd = math::forward(road_heading);
                    let aligned_heading = if road_fwd.dot(dir_node) >= 0.0 {
                        road_heading
                    } else {
                        math::wrap_angle(road_heading + core::f32::consts::PI)
                    };
                    let right = math::basis(aligned_heading)[0];
                    return Vec3::new(
                        node.x + right.x * LANE_OFFSET_M,
                        node.y + right.y * LANE_OFFSET_M,
                        node.z,
                    );
                }
            }
        }
        wp
    }

    /// Computes steer, throttle, and brake for one control tick.
    pub fn step(
        &mut self,
        here: Vec3,
        heading: f32,
        speed: f32,
        target: Vec3,
        dist_to_wp: f32,
        max_speed_mps: f32,
        obstacle: Option<ObstacleAhead>,
        player_steering: bool,
    ) -> SmartCommand {
        let to = Vec3::new(target.x - here.x, target.y - here.y, 0.0);
        let angle_err = if to.length() > 0.25 {
            math::wrap_angle(math::heading_of(to) - heading)
        } else {
            0.0
        };
        let abs_err = angle_err.abs();

        // 1. Speed-adaptive cornering cap: full cruise on straights, smooth slowdown into sharp turns.
        let corner_factor = if abs_err <= 0.12 {
            1.0
        } else if abs_err >= 0.85 {
            0.30
        } else {
            1.0 - ((abs_err - 0.12) / (0.85 - 0.12)) * 0.70
        };
        let mut target_speed = (max_speed_mps * corner_factor).max(7.5_f32.min(max_speed_mps));

        // 2. Smooth arrival slowdown within 65 m of the waypoint.
        if dist_to_wp < 65.0 {
            let arrive_cap = (dist_to_wp * 0.28).clamp(5.0, max_speed_mps);
            target_speed = target_speed.min(arrive_cap);
        }

        // 3. Obstacle & traffic braking + gentle lane-offset avoidance around stopped cars.
        let mut avoid_bias = 0.0f32;
        let mut hard_stop = false;
        if let Some(obs) = obstacle {
            let stop_dist = if obs.is_ped { 11.0 } else { 8.5 };
            let safe_dist = if obs.is_ped {
                12.0 + speed * 1.25
            } else {
                8.5 + speed * 1.15
            };
            if obs.dist_m <= stop_dist {
                target_speed = 0.0;
                hard_stop = true;
            } else if obs.dist_m < safe_dist {
                let frac = ((obs.dist_m - stop_dist) / (safe_dist - stop_dist)).clamp(0.0, 1.0);
                let match_speed = if obs.is_ped { 0.0 } else { (obs.speed_mps * 0.92).max(0.0) };
                let obs_cap = match_speed + (target_speed - match_speed) * frac;
                target_speed = target_speed.min(obs_cap);
            }
            // Gentle lateral nudge around nearly stationary vehicles ahead (only when safe room exists).
            if !obs.is_ped && obs.speed_mps < 3.0 && obs.dist_m >= 9.0 && obs.dist_m <= 26.0 {
                // obs.lateral_m > 0 means obstacle is slightly to our right -> steer left (+), else right (-).
                avoid_bias = if obs.lateral_m >= 0.0 { 0.26 } else { -0.26 };
            }
        }

        // 4. PD steering with speed-adaptive gain & low-pass smoothing (or yield to player).
        let steer = if player_steering {
            self.prev_err = angle_err;
            self.prev_steer = 0.0;
            None
        } else {
            let gain = (1.35 / (1.0 + speed * 0.045)).clamp(0.45, 1.35);
            let d_err = math::wrap_angle(angle_err - self.prev_err);
            let raw = (angle_err * gain + d_err * 0.35 + avoid_bias).clamp(-1.0, 1.0);
            let smoothed = (self.prev_steer + (raw - self.prev_steer) * 0.45).clamp(-1.0, 1.0);
            self.prev_err = angle_err;
            self.prev_steer = smoothed;
            Some(smoothed)
        };

        // 5. Progressive throttle & brake.
        let (throttle, brake) = if hard_stop || target_speed <= 0.1 {
            (0.0, if speed > 0.5 { 0.90 } else { 0.45 })
        } else {
            let speed_err = target_speed - speed;
            if speed_err > 0.4 {
                ((speed_err * 0.18).clamp(0.08, 0.85), 0.0)
            } else if speed_err < -0.6 {
                (0.0, ((-speed_err) * 0.22).clamp(0.10, 1.0))
            } else {
                (0.04, 0.0)
            }
        };

        SmartCommand { steer, throttle, brake }
    }
}

/// Scans nearby vehicles and peds for the closest obstacle ahead in our lane corridor.
fn scan_obstacle(g: &Game<'_>, my_car: &Vehicle<'_>, here: Vec3, heading: f32) -> Option<ObstacleAhead> {
    let [right, fwd, _] = math::basis(heading);
    let my_addr = my_car.entity().address();
    let my_ped_addr = g.player().ok().map(|p| p.entity().address()).unwrap_or(0);
    let mut best: Option<ObstacleAhead> = None;

    for v in g.vehicles() {
        if v.entity().address() == my_addr {
            continue;
        }
        let Ok(pos) = v.position() else { continue };
        if (pos.z - here.z).abs() > 3.5 {
            continue;
        }
        let rel = Vec3::new(pos.x - here.x, pos.y - here.y, 0.0);
        let lon = rel.dot(fwd);
        if !(1.5..=42.0).contains(&lon) {
            continue;
        }
        let lat = rel.dot(right);
        if lat.abs() > 2.6 {
            continue;
        }
        if best.is_none_or(|b| lon < b.dist_m) {
            best = Some(ObstacleAhead {
                dist_m: lon,
                lateral_m: lat,
                speed_mps: v.speed().unwrap_or(0.0),
                is_ped: false,
            });
        }
    }

    for p in g.peds() {
        if p.entity().address() == my_ped_addr {
            continue;
        }
        if p.vehicle().ok().flatten().is_some() {
            continue;
        }
        let Ok(pos) = p.position() else { continue };
        if (pos.z - here.z).abs() > 2.5 {
            continue;
        }
        let rel = Vec3::new(pos.x - here.x, pos.y - here.y, 0.0);
        let lon = rel.dot(fwd);
        if !(1.5..=28.0).contains(&lon) {
            continue;
        }
        let lat = rel.dot(right);
        if lat.abs() > 1.8 {
            continue;
        }
        if best.is_none_or(|b| lon < b.dist_m) {
            best = Some(ObstacleAhead {
                dist_m: lon,
                lateral_m: lat,
                speed_mps: 0.0,
                is_ped: true,
            });
        }
    }

    best
}

/// Live closed-loop Smart Auto-Drive trip state.
pub struct SmartTrip {
    gen: u32,
    target_mode: TargetMode,
    last_kind: TargetKind,
    tracked_blip: Option<u32>,
    car: Option<ScriptHandle>,
    ctrl: SmartController,
    ticks: u32,
}

impl Default for SmartTrip {
    fn default() -> Self {
        Self {
            gen: 0,
            target_mode: TargetMode::Auto,
            last_kind: TargetKind::Waypoint,
            tracked_blip: None,
            car: None,
            ctrl: SmartController::default(),
            ticks: 0,
        }
    }
}

impl SmartTrip {
    pub fn new(gen: u32, target_mode: TargetMode, initial: ResolvedTarget) -> Self {
        Self {
            gen,
            target_mode,
            last_kind: initial.kind,
            tracked_blip: initial.blip_id,
            ..Self::default()
        }
    }

    /// One 20 Hz control tick; returns `false` once the trip ends.
    pub fn tick(
        &mut self,
        g: &Game<'_>,
        active: &core::sync::atomic::AtomicBool,
        trip_gen: &AtomicU32,
        arrive_m: f32,
        max_speed_mps: f32,
        road_node_fn: fn(&Game<'_>, Vec3) -> Option<(Vec3, f32)>,
    ) -> bool {
        if trip_gen.load(Ordering::Relaxed) != self.gen {
            return false;
        }
        self.ticks += 1;
        let Ok(me) = g.player() else {
            return self.end(g, active, trip_gen, None, None);
        };
        let car = match me.vehicle() {
            Ok(Some(c)) if c.driver().ok().flatten().is_some_and(|d| d.address() == me.address()) => c,
            _ => return self.end(g, active, trip_gen, None, Some("Smart Auto-Drive off: you left the driver's seat.")),
        };
        let veh_addr = car.entity().address();
        if !active.load(Ordering::Relaxed) {
            return self.end(g, active, trip_gen, Some(veh_addr), Some("Smart Auto-Drive off."));
        }
        let handle = car.handle().ok();
        if self.car.is_some() && self.car != handle {
            return self.end(g, active, trip_gen, Some(veh_addr), Some("Smart Auto-Drive off: you changed vehicles."));
        }
        self.car = handle;

        // Braking or handbrake hands control back; steering is yielded live without cancelling!
        if self.ticks > 4 {
            let brake_in = controls::value(g, BRAKE).max(controls::value(g, HANDBRAKE));
            if brake_in > BRAKE_TAKEOVER {
                return self.end(g, active, trip_gen, Some(veh_addr), Some("Smart Auto-Drive off: you braked."));
            }
        }
        let (Ok(here), Ok(heading)) = (car.position(), car.heading()) else {
            return true;
        };
        let live_target = resolve_live_target(g, self.target_mode, here, self.tracked_blip);
        let resolved = match evaluate_target_tick(here, live_target, self.last_kind, arrive_m) {
            TargetTickOutcome::Lost(TargetKind::MissionMarker) => {
                return self.end(
                    g,
                    active,
                    trip_gen,
                    Some(veh_addr),
                    Some("Smart Auto-Drive off: the mission marker is no longer active."),
                );
            }
            TargetTickOutcome::Lost(TargetKind::Waypoint) => {
                return self.end(
                    g,
                    active,
                    trip_gen,
                    Some(veh_addr),
                    Some("Smart Auto-Drive off: the waypoint was removed."),
                );
            }
            TargetTickOutcome::Arrived(TargetKind::MissionMarker) => {
                write_channels(veh_addr, 0.0, 0.9, Some(0.0), 400);
                return self.end(g, active, trip_gen, None, Some("Smart Auto-Drive: arrived at mission marker."));
            }
            TargetTickOutcome::Arrived(TargetKind::Waypoint) => {
                write_channels(veh_addr, 0.0, 0.9, Some(0.0), 400);
                return self.end(g, active, trip_gen, None, Some("Smart Auto-Drive: you have arrived."));
            }
            TargetTickOutcome::Drive(t) => t,
        };
        self.last_kind = resolved.kind;
        self.tracked_blip = resolved.blip_id;
        let (wx, wy) = (resolved.x, resolved.y);
        let to_go = Vec3::new(here.x, here.y, 0.0).distance(Vec3::new(wx, wy, 0.0));

        let speed = car.speed().unwrap_or(0.0);
        let lookahead = (14.0 + speed * 1.1).clamp(14.0, 48.0);
        let to_wp = Vec3::new(wx - here.x, wy - here.y, 0.0);
        let dir_wp = if to_go > 0.5 { to_wp * (1.0 / to_go) } else { math::forward(heading) };
        let probe = Vec3::new(here.x + dir_wp.x * lookahead, here.y + dir_wp.y * lookahead, here.z);
        let node = road_node_fn(g, probe);
        let target = SmartController::pick_target(here, (wx, wy), node, lookahead);

        let obstacle = scan_obstacle(g, &car, here, heading);
        let player_steering = controls::value(g, STEER).abs() > STEER_OVERRIDE;
        let cmd = self.ctrl.step(here, heading, speed, target, to_go, max_speed_mps, obstacle, player_steering);

        if !write_channels(veh_addr, cmd.throttle, cmd.brake, cmd.steer, CHANNEL_TTL_MS) {
            return self.end(g, active, trip_gen, None, Some("Smart Auto-Drive off: vehicle control channel unavailable."));
        }
        true
    }

    fn end(
        &mut self,
        g: &Game<'_>,
        active: &core::sync::atomic::AtomicBool,
        trip_gen: &AtomicU32,
        release_veh: Option<usize>,
        msg: Option<&str>,
    ) -> bool {
        if trip_gen.load(Ordering::Relaxed) == self.gen {
            active.store(false, Ordering::Relaxed);
        }
        if let Some(addr) = release_veh {
            write_channels(addr, 0.0, 0.0, None, 20);
        }
        if let Some(m) = msg {
            let _ = g.notify(m);
            viper::log!("{m}");
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_ahead_accelerates_with_zero_steer() {
        let mut ctrl = SmartController::default();
        let here = Vec3::new(0.0, 0.0, 0.0);
        // Heading 0 = facing North (0, +1). Target straight ahead at (0, 200).
        let cmd = ctrl.step(here, 0.0, 5.0, Vec3::new(0.0, 200.0, 0.0), 200.0, 25.0, None, false);
        assert!(cmd.steer.unwrap().abs() < 1e-3, "expected ~0 steer, got {:?}", cmd.steer);
        assert!(cmd.throttle > 0.3 && cmd.brake == 0.0, "expected smooth acceleration: {cmd:?}");
    }

    #[test]
    fn steering_sign_left_positive_right_negative() {
        let here = Vec3::new(0.0, 0.0, 0.0);
        // Heading 0 = North. West (-50, 50) is LEFT -> positive steer.
        let mut left_ctrl = SmartController::default();
        let left = left_ctrl.step(here, 0.0, 10.0, Vec3::new(-50.0, 50.0, 0.0), 200.0, 25.0, None, false);
        assert!(left.steer.unwrap() > 0.2, "left target must produce positive steer: {left:?}");

        // East (+50, 50) is RIGHT -> negative steer.
        let mut right_ctrl = SmartController::default();
        let right = right_ctrl.step(here, 0.0, 10.0, Vec3::new(50.0, 50.0, 0.0), 200.0, 25.0, None, false);
        assert!(right.steer.unwrap() < -0.2, "right target must produce negative steer: {right:?}");
    }

    #[test]
    fn sharp_corner_slows_down_and_brakes_when_fast() {
        let mut ctrl = SmartController::default();
        let here = Vec3::new(0.0, 0.0, 0.0);
        // Heading North at 25 m/s (~56 mph), 90-degree left turn target at (-30, 0).
        let cmd = ctrl.step(here, 0.0, 25.0, Vec3::new(-30.0, 0.0, 0.0), 200.0, 28.0, None, false);
        assert_eq!(cmd.throttle, 0.0, "must lift throttle for sharp turn at high speed");
        assert!(cmd.brake > 0.5, "must brake into sharp turn at high speed: {cmd:?}");
        assert!(cmd.steer.unwrap() > 0.2);
    }

    #[test]
    fn obstacle_ahead_brakes_and_avoids_stopped_car() {
        let mut ctrl = SmartController::default();
        let here = Vec3::new(0.0, 0.0, 0.0);
        // Close car 6 m ahead -> hard stop!
        let close = ObstacleAhead { dist_m: 6.0, lateral_m: 0.2, speed_mps: 0.0, is_ped: false };
        let stop = ctrl.step(here, 0.0, 12.0, Vec3::new(0.0, 200.0, 0.0), 200.0, 25.0, Some(close), false);
        assert_eq!(stop.throttle, 0.0);
        assert!(stop.brake >= 0.85, "close obstacle must brake firmly: {stop:?}");

        // Parked car 18 m ahead slightly to our right (+0.5 m) -> gentle left steer bias (+).
        let mut avoid_ctrl = SmartController::default();
        let parked = ObstacleAhead { dist_m: 18.0, lateral_m: 0.5, speed_mps: 0.0, is_ped: false };
        let avoid = avoid_ctrl.step(here, 0.0, 15.0, Vec3::new(0.0, 200.0, 0.0), 200.0, 25.0, Some(parked), false);
        assert!(avoid.steer.unwrap() > 0.05, "parked car on right must nudge steer left: {avoid:?}");
    }

    #[test]
    fn player_steering_override_yields_steer_channel() {
        let mut ctrl = SmartController::default();
        let here = Vec3::new(0.0, 0.0, 0.0);
        let cmd = ctrl.step(here, 0.0, 15.0, Vec3::new(-50.0, 50.0, 0.0), 200.0, 25.0, None, true);
        assert_eq!(cmd.steer, None, "manual steering must yield KEY_STEER cleanly");
        assert!(cmd.throttle >= 0.0);
    }

    #[test]
    fn pick_target_uses_aligned_road_node_with_lane_offset_and_rejects_backwards() {
        let here = Vec3::new(0.0, 0.0, 0.0);
        let wp = (0.0, 300.0);
        // Road node 25 m North, heading 0 (North) -> right vector is (+1, 0), lane offset +1.8 m East.
        let picked = SmartController::pick_target(here, wp, Some((Vec3::new(0.0, 25.0, 0.0), 0.0)), 30.0);
        assert!((picked.x - LANE_OFFSET_M).abs() < 1e-3 && (picked.y - 25.0).abs() < 1e-3);

        // Road node behind us (-20 m South) -> rejected, falls back to waypoint.
        let fallback = SmartController::pick_target(here, wp, Some((Vec3::new(0.0, -20.0, 0.0), 0.0)), 30.0);
        assert_eq!(fallback, Vec3::new(0.0, 300.0, 0.0));
    }
}
