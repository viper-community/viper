//! Sandbox Toys (17 toys), Human-Scale Object Spawner (4,774 props across 19 groups + custom hash),
//! and Persistent Saved Prop Sets (`g.store()`).

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::commands::Args;
use viper::controls::{self, Control};
use viper::menu::{Menu, Page, Row};
use viper::query::Hits;
use viper::{DamageType, Flow, Game, Model, Result, ScriptHandle, TaskId, Vec3};

use crate::data::ci_contains;
use crate::data::props::{PROPS, PROP_GROUPS};

pub const PAGE_SANDBOX_TOYS: u32 = 400;
pub const PAGE_PROP_SPAWNER: u32 = 401;
pub const PAGE_PROP_LIST: u32 = 402;
pub const PAGE_PROP_SETS: u32 = 403;
pub const PAGE_PROP_SET_DETAIL: u32 = 404;

const MAX_DISPLAY_ROWS: usize = 160;
const MAX_TRACKED_PROPS: usize = 64;

// Verified GTA VI 1.0.2.1 sandbox native hashes.
const HASH_SET_EXPLOSIVE_AMMO_CHEAT: u64 = 0xFC2F_B742_A0E6_A6F3;
const HASH_SET_FORCE_PLAYER_CHEAT_FLAG: u64 = 0x080F_FE81_EDA3_499E;
const HASH_GET_PED_LAST_WEAPON_IMPACT: u64 = 0x6C87_037D_8038_A882;
const HASH_IS_PED_JUMPING: u64 = 0xFF5F_4068_3125_43A6;
const HASH_IS_PED_IN_MELEE_COMBAT: u64 = 0xE152_AEA6_B1DF_64D3;
const HASH_GET_MELEE_TARGET_FOR_PED: u64 = 0xED68_02C6_E75C_1611;
const HASH_SET_INTERIOR_DIRT_COLOUR: u64 = 0xF572_D40E_6E37_C972;

#[repr(C, align(16))]
struct AlignedVec3 {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

fn sin_f32(mut x: f32) -> f32 {
    const PI: f32 = core::f32::consts::PI;
    const TWO_PI: f32 = 2.0 * PI;
    while x > PI {
        x -= TWO_PI;
    }
    while x < -PI {
        x += TWO_PI;
    }
    if x > PI * 0.5 {
        x = PI - x;
    } else if x < -PI * 0.5 {
        x = -PI - x;
    }
    let x2 = x * x;
    x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0 - x2 * (1.0 / 5040.0))))
}

fn cos_f32(x: f32) -> f32 {
    sin_f32(x + core::f32::consts::FRAC_PI_2)
}

#[derive(Default, Clone, Copy)]
pub struct ToysConfig {
    pub super_jump: bool,
    pub explosive_melee: bool,
    pub explosive_ammo: bool,
    pub fire_ammo: bool,
    pub forcefield: bool,
    pub veh_magnet: bool,
    pub gravity_gun: bool,
    pub launch_pulse: bool,
    pub meteor_shower: bool,
    pub black_hole: bool,
    pub speedometer: bool,
    pub rainbow_car: bool,
    pub super_brake: bool,
    pub veh_jump: bool,
    pub slowmo_aim: bool,
    pub chaos_riot: bool,
}

impl ToysConfig {
    pub fn any_ticking(&self) -> bool {
        self.super_jump
            || self.explosive_melee
            || self.explosive_ammo
            || self.fire_ammo
            || self.forcefield
            || self.veh_magnet
            || self.gravity_gun
            || self.launch_pulse
            || self.meteor_shower
            || self.black_hole
            || self.speedometer
            || self.rainbow_car
            || self.super_brake
            || self.veh_jump
            || self.slowmo_aim
            || self.chaos_riot
    }
}

#[derive(Default)]
struct ToysRuntime {
    tick_count: u64,
    last_jump_ms: u64,
    last_veh_jump_ms: u64,
    last_melee_ms: u64,
    last_meteor_ms: u64,
    last_launch_ms: u64,
    last_speedo_ms: u64,
    last_riot_ms: u64,
    last_impact: Vec3,
    grabbed_entity: Option<ScriptHandle>,
    slowmo_engaged: bool,
    rng: u64,
}

#[derive(Clone)]
struct SpawnedPropRecord {
    handle: ScriptHandle,
    model: Model,
    name: String,
}

pub struct SandboxPropsState {
    pub toys: Rc<RefCell<ToysConfig>>,
    runtime: Rc<RefCell<ToysRuntime>>,
    toys_task: Option<TaskId>,
    // Props spawner state
    prop_group_filter: Option<u8>,
    listed_props: Vec<usize>,
    spawned: Rc<RefCell<Vec<SpawnedPropRecord>>>,
    // Saved prop sets browsing
    listed_sets: Vec<String>,
    selected_set: String,
}

impl Default for SandboxPropsState {
    fn default() -> Self {
        Self {
            toys: Rc::new(RefCell::new(ToysConfig::default())),
            runtime: Rc::new(RefCell::new(ToysRuntime {
                rng: 0x1234_5678_9ABC_DEF0,
                ..ToysRuntime::default()
            })),
            toys_task: None,
            prop_group_filter: None,
            listed_props: Vec::new(),
            spawned: Rc::new(RefCell::new(Vec::new())),
            listed_sets: Vec::new(),
            selected_set: String::new(),
        }
    }
}

fn next_rand(rng: &mut u64) -> u64 {
    *rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *rng;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn rand_f32(rng: &mut u64, lo: f32, hi: f32) -> f32 {
    let u = ((next_rand(rng) >> 40) as f32) / ((1u32 << 24) as f32);
    lo + u * (hi - lo)
}

fn set_cheat_flags(g: &Game<'_>, explosive_ammo: bool, fire_ammo: bool) {
    unsafe {
        let mut a1 = Args::new();
        a1.i32(0).bool(explosive_ammo);
        let _ = g.call_by_hash(HASH_SET_EXPLOSIVE_AMMO_CHEAT, &a1, 0);
        let mut a2 = Args::new();
        a2.i32(0).bool(fire_ammo);
        let _ = g.call_by_hash(HASH_SET_FORCE_PLAYER_CHEAT_FLAG, &a2, 0);
    }
}

/// One-shot Toy #8: Launch Nearby Vehicles skyward.
pub fn trigger_launch_nearby_vehicles(g: &Game<'_>) -> Result<usize> {
    let me = g.player()?;
    let my_veh = me.vehicle()?.and_then(|v| v.handle().ok());
    let mut launched = 0usize;
    for v in g.nearby_vehicles(45.0)? {
        if my_veh.is_some() && v.handle().ok() == my_veh {
            continue;
        }
        if v.set_velocity(Vec3::new(0.0, 0.0, 28.0)).is_ok() {
            launched += 1;
        }
    }
    Ok(launched)
}

/// One-shot Toy #9: EMP Blast (kills nearby vehicle engines & brakes them to a halt).
pub fn trigger_emp_blast(g: &Game<'_>) -> Result<usize> {
    let me = g.player()?;
    let my_veh = me.vehicle()?.and_then(|v| v.handle().ok());
    let here = me.position()?;
    let _ = g.add_explosion(here, 0, 0.0, true, true, 0.8);
    let mut hit = 0usize;
    for v in g.nearby_vehicles(50.0)? {
        if my_veh.is_some() && v.handle().ok() == my_veh {
            continue;
        }
        let _ = v.set_engine_on(false, true, true);
        let _ = v.set_velocity(Vec3::ZERO);
        hit += 1;
    }
    Ok(hit)
}

fn toys_tick(g: &Game<'_>, cfg: &ToysConfig, rt: &mut ToysRuntime) -> Result<()> {
    let now = g.now_ms();
    rt.tick_count = rt.tick_count.wrapping_add(1);
    let me = g.player()?;
    let my_pos = me.position()?;
    let my_ped_h = me.entity().handle()?;
    let my_veh = me.vehicle()?;
    let my_veh_h = my_veh.as_ref().and_then(|v| v.handle().ok());

    // 1. Super Jump
    if cfg.super_jump && my_veh.is_none() {
        let jumping = unsafe {
            let mut a = Args::new();
            a.handle(my_ped_h);
            g.call_by_hash(HASH_IS_PED_JUMPING, &a, 1)
                .is_some_and(|r| r.bool())
        };
        if (jumping || controls::just_pressed(g, controls::JUMP))
            && now.saturating_sub(rt.last_jump_ms) > 450
        {
            rt.last_jump_ms = now;
            let _ = me.set_proof(DamageType::FALL, true);
            let hdg = me.heading().unwrap_or(0.0);
            let fwd_x = -sin_f32(hdg);
            let fwd_y = cos_f32(hdg);
            let _ = me.entity().set_velocity(Vec3::new(fwd_x * 9.0, fwd_y * 9.0, 17.5));
        }
    }

    // 2. Explosive Melee
    if cfg.explosive_melee && now.saturating_sub(rt.last_melee_ms) > 550 {
        let in_melee = unsafe {
            let mut a = Args::new();
            a.handle(my_ped_h);
            g.call_by_hash(HASH_IS_PED_IN_MELEE_COMBAT, &a, 1)
                .is_some_and(|r| r.bool())
        };
        if in_melee {
            let target_h = unsafe {
                let mut a = Args::new();
                a.handle(my_ped_h);
                g.call_by_hash(HASH_GET_MELEE_TARGET_FOR_PED, &a, 2)
                    .map(|r| r.handle())
            };
            if let Some(th) = target_h {
                if let Ok(ent) = g.entity_from_handle(th) {
                    if let Ok(tpos) = ent.position() {
                        if tpos.distance(my_pos) < 4.0 {
                            rt.last_melee_ms = now;
                            let _ = me.set_proof(DamageType::EXPLOSION, true);
                            let _ = g.add_explosion(tpos, 2, 1.0, true, false, 0.4);
                        }
                    }
                }
            }
        }
    }

    // 3 & 4. Explosive Ammo & Fire Ammo (impact coord fallback in addition to cheat flags)
    if cfg.explosive_ammo || cfg.fire_ammo {
        let mut out = AlignedVec3 { x: 0.0, y: 0.0, z: 0.0, w: 0.0 };
        let hit = unsafe {
            let mut a = Args::new();
            a.handle(my_ped_h).ptr(&mut out as *mut AlignedVec3);
            g.call_by_hash(HASH_GET_PED_LAST_WEAPON_IMPACT, &a, 1)
                .is_some_and(|r| r.bool())
        };
        if hit {
            let p = Vec3::new(out.x, out.y, out.z);
            if p.distance(rt.last_impact) > 0.25 && p.distance(my_pos) > 1.5 {
                rt.last_impact = p;
                if cfg.explosive_ammo {
                    let _ = g.add_explosion(p, 2, 1.0, true, false, 0.5);
                }
                if cfg.fire_ammo {
                    let _ = g.add_explosion(p, 3, 0.6, true, false, 0.15);
                }
            }
        }
    }

    // 5. Forcefield (radial push away on nearby peds & vehicles)
    if cfg.forcefield {
        let radius = 16.0;
        let strength = 26.0;
        for v in g.nearby_vehicles(radius)? {
            if my_veh_h.is_some() && v.handle().ok() == my_veh_h {
                continue;
            }
            if let Ok(vp) = v.position() {
                let dx = vp.x - my_pos.x;
                let dy = vp.y - my_pos.y;
                let dist = crate::sqrt_f32(dx * dx + dy * dy).max(0.2);
                let atten = 1.0 - 0.5 * (dist / radius).min(1.0);
                let mag = strength * atten;
                let _ = v.set_velocity(Vec3::new((dx / dist) * mag, (dy / dist) * mag, 6.0));
            }
        }
        let my_addr = me.entity().address();
        for p in g.peds_near(my_pos, radius) {
            if p.entity().address() == my_addr {
                continue;
            }
            if let Ok(pp) = p.position() {
                let dx = pp.x - my_pos.x;
                let dy = pp.y - my_pos.y;
                let dist = crate::sqrt_f32(dx * dx + dy * dy).max(0.2);
                let _ = p.entity().set_velocity(Vec3::new((dx / dist) * 18.0, (dy / dist) * 18.0, 5.0));
            }
        }
    }

    // 6. Vehicle Magnet (pulls nearby vehicles toward a spot ahead of player)
    if cfg.veh_magnet {
        let anchor = me.ahead(12.0).unwrap_or(my_pos) + Vec3::new(0.0, 0.0, 3.0);
        for v in g.nearby_vehicles(45.0)? {
            if my_veh_h.is_some() && v.handle().ok() == my_veh_h {
                continue;
            }
            if let Ok(vp) = v.position() {
                let dx = anchor.x - vp.x;
                let dy = anchor.y - vp.y;
                let dz = anchor.z - vp.z;
                let d = crate::sqrt_f32(dx * dx + dy * dy + dz * dz).max(0.5);
                let spd = (d * 1.4).clamp(4.0, 28.0);
                let _ = v.set_velocity(Vec3::new((dx / d) * spd, (dy / d) * spd, (dz / d) * spd));
            }
        }
    }

    // 7. Gravity Gun (aim to grab entity, shoot to launch)
    if cfg.gravity_gun {
        let aiming = controls::pressed(g, controls::AIM);
        let firing = controls::pressed(g, controls::ATTACK);
        let cam = g.gameplay_camera();
        let dir = viper::camera::direction(cam.rotation);
        if aiming {
            if rt.grabbed_entity.is_none() {
                let from = cam.position;
                let to = from + dir * 65.0;
                if let Ok(Some(hit)) = g.raycast(from, to, Hits::EVERYTHING, Some(&*me)) {
                    if let Some(ent) = hit.entity {
                        if let Ok(eh) = ent.handle() {
                            if eh != my_ped_h && Some(eh) != my_veh_h {
                                rt.grabbed_entity = Some(eh);
                            }
                        }
                    }
                }
            }
            if let Some(eh) = rt.grabbed_entity {
                if let Ok(ent) = g.entity_from_handle(eh) {
                    if firing {
                        let _ = ent.set_velocity(dir * 75.0);
                        rt.grabbed_entity = None;
                    } else if let Ok(ep) = ent.position() {
                        let hold = cam.position + dir * 9.0;
                        let delta = hold - ep;
                        let vel = Vec3::new(
                            (delta.x * 6.0).clamp(-45.0, 45.0),
                            (delta.y * 6.0).clamp(-45.0, 45.0),
                            (delta.z * 6.0).clamp(-45.0, 45.0),
                        );
                        let _ = ent.set_velocity(vel);
                    }
                } else {
                    rt.grabbed_entity = None;
                }
            }
        } else {
            rt.grabbed_entity = None;
        }
    }

    // 8. Launch Nearby Vehicles (periodic pulse when toggled on)
    if cfg.launch_pulse && now.saturating_sub(rt.last_launch_ms) > 2_000 {
        rt.last_launch_ms = now;
        let _ = trigger_launch_nearby_vehicles(g);
    }

    // 10. Meteor Shower
    if cfg.meteor_shower && now.saturating_sub(rt.last_meteor_ms) > 900 {
        rt.last_meteor_ms = now;
        let ang = rand_f32(&mut rt.rng, 0.0, core::f32::consts::TAU);
        let dist = rand_f32(&mut rt.rng, 14.0, 46.0);
        let impact = Vec3::new(
            my_pos.x + cos_f32(ang) * dist,
            my_pos.y + sin_f32(ang) * dist,
            my_pos.z + 1.0,
        );
        let _ = g.add_explosion(impact, 2, 1.5, true, false, 0.7);
    }

    // 11. Black Hole (swirling vortex ahead of player)
    if cfg.black_hole {
        let core = me.ahead(22.0).unwrap_or(my_pos) + Vec3::new(0.0, 0.0, 7.0);
        let radius = 48.0;
        let pull = 24.0;
        let swirl = 0.45;
        for v in g.nearby_vehicles(radius)? {
            if my_veh_h.is_some() && v.handle().ok() == my_veh_h {
                continue;
            }
            if let Ok(vp) = v.position() {
                let dx = core.x - vp.x;
                let dy = core.y - vp.y;
                let dz = core.z - vp.z;
                let d = crate::sqrt_f32(dx * dx + dy * dy + dz * dz).max(0.5);
                let ux = dx / d;
                let uy = dy / d;
                let uz = dz / d;
                let spd = pull * (0.4 + 0.6 * (1.0 - (d / radius).min(1.0))) + 2.0;
                let sw = spd * swirl;
                let _ = v.set_velocity(Vec3::new(ux * spd - uy * sw, uy * spd + ux * sw, uz * spd));
            }
        }
        let my_addr = me.entity().address();
        for p in g.peds_near(core, radius) {
            if p.entity().address() == my_addr {
                continue;
            }
            if let Ok(pp) = p.position() {
                let dx = core.x - pp.x;
                let dy = core.y - pp.y;
                let dz = core.z - pp.z;
                let d = crate::sqrt_f32(dx * dx + dy * dy + dz * dz).max(0.5);
                let _ = p.entity().set_velocity(Vec3::new((dx / d) * 16.0, (dy / d) * 16.0, (dz / d) * 16.0));
            }
        }
    }

    // 12. Speedometer HUD
    if cfg.speedometer && now.saturating_sub(rt.last_speedo_ms) > 250 {
        if let Some(ref car) = my_veh {
            rt.last_speedo_ms = now;
            let mps = car.speed().unwrap_or(0.0);
            let mph = mps * 2.23694;
            let kmh = mps * 3.6;
            let _ = g.clear_help_text();
            let _ = g.help_text(&format!("SPEED: {mph:.0} MPH  ({kmh:.0} KM/H)"), 1200);
        }
    }

    // 13. Rainbow Car
    if cfg.rainbow_car {
        if let Some(ref car) = my_veh {
            if let Ok(vh) = car.handle() {
                let phase = ((rt.tick_count / 3) % 360) as f32 * core::f32::consts::PI / 180.0;
                let r = ((sin_f32(phase) * 0.5 + 0.5) * 255.0) as i32;
                let gr = ((sin_f32(phase + 2.094) * 0.5 + 0.5) * 255.0) as i32;
                let b = ((sin_f32(phase + 4.188) * 0.5 + 0.5) * 255.0) as i32;
                unsafe {
                    let mut a = Args::new();
                    a.handle(vh).i32(r).i32(gr).i32(b);
                    let _ = g.call_by_hash(HASH_SET_INTERIOR_DIRT_COLOUR, &a, 0);
                }
            }
        }
    }

    // 14. Super Brake
    if cfg.super_brake {
        if let Some(ref car) = my_veh {
            let brake = controls::value(g, Control::named("INPUT_VEH_BRAKE"));
            let handbrake = controls::pressed(g, Control::named("INPUT_VEH_HANDBRAKE"));
            if brake > 0.35 || handbrake {
                if let Ok(v) = car.velocity() {
                    let _ = car.set_velocity(Vec3::new(v.x * 0.55, v.y * 0.55, v.z.min(0.0)));
                }
            }
        }
    }

    // 15. Vehicle Jump
    if cfg.veh_jump {
        if let Some(ref car) = my_veh {
            let horn = controls::pressed(g, Control::named("INPUT_VEH_HORN"));
            let jump = controls::pressed(g, controls::JUMP);
            if (horn || jump) && now.saturating_sub(rt.last_veh_jump_ms) > 650 {
                rt.last_veh_jump_ms = now;
                if let Ok(v) = car.velocity() {
                    let _ = car.set_velocity(Vec3::new(v.x, v.y, (v.z + 14.0).clamp(10.0, 28.0)));
                }
            }
        }
    }

    // 16. Slow-Mo Aim
    if cfg.slowmo_aim {
        let aiming = controls::pressed(g, controls::AIM);
        if aiming && !rt.slowmo_engaged {
            rt.slowmo_engaged = true;
            let _ = g.set_slow_motion(Some(0.3));
        } else if !aiming && rt.slowmo_engaged {
            rt.slowmo_engaged = false;
            let _ = g.set_slow_motion(None);
        }
    } else if rt.slowmo_engaged {
        rt.slowmo_engaged = false;
        let _ = g.set_slow_motion(None);
    }

    // 17. Chaos Riot
    if cfg.chaos_riot && now.saturating_sub(rt.last_riot_ms) > 1_800 {
        rt.last_riot_ms = now;
        let my_addr = me.entity().address();
        let peds = g.peds_near(my_pos, 40.0);
        let mut prev_ped: Option<viper::Ped<'_>> = None;
        for p in peds {
            if p.entity().address() == my_addr || !p.entity().is_ambient().unwrap_or(false) {
                continue;
            }
            if let Some(ref other) = prev_ped {
                let _ = p.fight(other);
            } else {
                let _ = p.flee_from(&me.entity());
            }
            prev_ped = Some(p);
        }
    }

    Ok(())
}

/// Persistent Saved Prop Sets helpers (`g.store()`).
const STORE_PROPSET_INDEX: &str = "trainer.propsets.index";

fn propset_key(name: &str) -> String {
    format!("trainer.propsets.data.{name}")
}

fn list_saved_prop_sets(g: &Game<'_>) -> Vec<String> {
    match g.store().get(STORE_PROPSET_INDEX) {
        Some(s) => s
            .split('|')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect(),
        None => Vec::new(),
    }
}

fn save_prop_set_index(g: &Game<'_>, names: &[String]) {
    let joined = names.join("|");
    let _ = g.store().set(STORE_PROPSET_INDEX, joined.as_str());
    let _ = g.store().save();
}

fn save_current_props_as_set(
    g: &Game<'_>,
    name: &str,
    spawned: &[SpawnedPropRecord],
) -> Result<usize> {
    let me = g.player()?;
    let anchor = me.position()?;
    let heading = me.heading().unwrap_or(0.0);
    let c = cos_f32(-heading);
    let s = sin_f32(-heading);

    let mut lines = Vec::new();
    for rec in spawned {
        let Ok(ent) = g.entity_from_handle(rec.handle) else {
            continue;
        };
        let Ok(pos) = ent.position() else { continue };
        let h = ent.heading().unwrap_or(heading);
        let wx = pos.x - anchor.x;
        let wy = pos.y - anchor.y;
        let wz = pos.z - anchor.z;
        // Rotate into player-local frame so loading at any heading preserves layout.
        let lx = c * wx - s * wy;
        let ly = s * wx + c * wy;
        let lh = h - heading;
        lines.push(format!("{:016X},{:.3},{:.3},{:.3},{:.3}", rec.model.hash(), lx, ly, wz, lh));
    }
    if lines.is_empty() {
        return Ok(0);
    }
    let payload = lines.join(";");
    let _ = g.store().set(&propset_key(name), payload.as_str());
    let mut idx = list_saved_prop_sets(g);
    if !idx.iter().any(|x| x == name) {
        idx.push(String::from(name));
    }
    save_prop_set_index(g, &idx);
    Ok(lines.len())
}

fn spawn_saved_prop_set(
    g: &Game<'_>,
    name: &str,
    spawned: &Rc<RefCell<Vec<SpawnedPropRecord>>>,
) -> Result<usize> {
    let Some(payload) = g.store().get(&propset_key(name)) else {
        return Ok(0);
    };
    let me = g.player()?;
    let anchor = me.position()?;
    let heading = me.heading().unwrap_or(0.0);
    let c = cos_f32(heading);
    let s = sin_f32(heading);
    let mut placed = 0usize;

    for item in payload.split(';') {
        let parts: Vec<&str> = item.split(',').collect();
        if parts.len() != 5 {
            continue;
        }
        let Ok(hash) = u64::from_str_radix(parts[0], 16) else { continue };
        let (Ok(lx), Ok(ly), Ok(lz), Ok(lh)) = (
            parts[1].parse::<f32>(),
            parts[2].parse::<f32>(),
            parts[3].parse::<f32>(),
            parts[4].parse::<f32>(),
        ) else {
            continue;
        };
        let wx = anchor.x + c * lx - s * ly;
        let wy = anchor.y + s * lx + c * ly;
        let wz = anchor.z + lz;
        let pos = Vec3::new(wx, wy, wz);
        let model = Model::from_hash(hash);
        if let Ok(obj) = g.spawn_object_on_ground(model, pos, heading + lh) {
            if let Ok(h) = obj.entity().handle() {
                let mut list = spawned.borrow_mut();
                if list.len() < MAX_TRACKED_PROPS {
                    list.push(SpawnedPropRecord {
                        handle: h,
                        model,
                        name: format!("0x{hash:016X}"),
                    });
                }
            }
            placed += 1;
        }
    }
    Ok(placed)
}

fn spawn_tracked_prop(
    g: &Game<'_>,
    model: Model,
    label: String,
    spawned: &Rc<RefCell<Vec<SpawnedPropRecord>>>,
) -> Result<()> {
    let me = g.player()?;
    let at = me.ahead(2.5)?;
    let heading = me.heading()?;
    match g.spawn_object_on_ground(model, at, heading) {
        Ok(obj) => {
            if let Ok(h) = obj.entity().handle() {
                let mut list = spawned.borrow_mut();
                if list.len() >= MAX_TRACKED_PROPS {
                    list.remove(0);
                }
                list.push(SpawnedPropRecord {
                    handle: h,
                    model,
                    name: label.clone(),
                });
            }
            let _ = g.notify(&format!("Spawned prop: {label}"));
            Ok(())
        }
        Err(_) => {
            // Request streaming once and retry briefly if not resident.
            let _ = g.request_model(model);
            let sp = Rc::clone(spawned);
            let lbl = label.clone();
            g.after(500, move |g| {
                let me = g.player()?;
                let at = me.ahead(2.5)?;
                let heading = me.heading()?;
                match g.spawn_object_on_ground(model, at, heading) {
                    Ok(obj) => {
                        if let Ok(h) = obj.entity().handle() {
                            let mut list = sp.borrow_mut();
                            if list.len() < MAX_TRACKED_PROPS {
                                list.push(SpawnedPropRecord {
                                    handle: h,
                                    model,
                                    name: lbl.clone(),
                                });
                            }
                        }
                        let _ = g.notify(&format!("Spawned prop: {lbl}"));
                    }
                    Err(_) => {
                        let _ = g.notify(&format!("Prop not loaded in area: {lbl}"));
                    }
                }
                Ok(())
            });
            Ok(())
        }
    }
}

impl SandboxPropsState {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_SANDBOX_TOYS..=PAGE_PROP_SET_DETAIL).contains(&page)
    }

    pub fn toys_page(&self) -> Page {
        let t = *self.toys.borrow();
        Page::new(
            PAGE_SANDBOX_TOYS,
            "Sandbox Toys (17)",
            alloc::vec![
                Row::toggle("1. Super Jump", t.super_jump).id("super_jump").description("High-arc super jump with fall protection."),
                Row::toggle("2. Explosive Melee", t.explosive_melee).id("explosive_melee").description("Melee attacks detonate enemies on impact."),
                Row::toggle("3. Explosive Ammo", t.explosive_ammo).id("explosive_ammo").description("Every fired round explodes on impact."),
                Row::toggle("4. Fire Ammo", t.fire_ammo).id("fire_ammo").description("Ignites targets and ground on impact."),
                Row::toggle("5. Forcefield", t.forcefield).id("forcefield").description("Pushes all nearby peds and vehicles radially away from you."),
                Row::toggle("6. Vehicle Magnet", t.veh_magnet).id("veh_magnet").description("Pulls nearby vehicles smoothly toward a point ahead of you."),
                Row::toggle("7. Gravity Gun", t.gravity_gun).id("gravity_gun").description("Aim at any entity to levitate it; press Attack to launch it."),
                Row::action("8. Launch Nearby Vehicles (Blast)")
                    .id("launch_once")
                    .detail("BLAST")
                    .description("Instantly launches all nearby vehicles skyward."),
                Row::toggle("   Launch Nearby Vehicles (Pulse)", t.launch_pulse)
                    .id("launch_pulse")
                    .no_remember()
                    .description("Continuously launches nearby vehicles every 2 seconds."),
                Row::action("9. EMP Blast")
                    .id("emp_blast")
                    .detail("SHOCKWAVE")
                    .description("Disables engines and halts all nearby vehicles within 50m."),
                Row::toggle("10. Meteor Shower", t.meteor_shower).id("meteor_shower").description("Rains explosive fireballs around the player."),
                Row::toggle("11. Black Hole", t.black_hole).id("black_hole").description("Swirling vortex ahead of you sucking in peds and vehicles."),
                Row::toggle("12. Speedometer HUD", t.speedometer).id("speedometer").description("Shows live MPH / KM/H vehicle speed on screen while driving."),
                Row::toggle("13. Rainbow Car", t.rainbow_car).id("rainbow_car").description("Smoothly cycles vehicle accent / interior tint colors."),
                Row::toggle("14. Super Brake", t.super_brake).id("super_brake").description("Instant high-G braking when pressing Brake or Handbrake."),
                Row::toggle("15. Vehicle Jump", t.veh_jump).id("veh_jump").description("Press Jump or Horn while driving to hop your vehicle."),
                Row::toggle("16. Slow-Mo Aim", t.slowmo_aim).id("slowmo_aim").description("Automatically slows time to 0.3x while aiming a weapon."),
                Row::toggle("17. Chaos Riot", t.chaos_riot).id("chaos_riot").description("Nearby pedestrians panic and break out into chaos."),
                Row::action("Disable All Sandbox Toys")
                    .id("toys_disable_all")
                    .detail("OFF")
                    .description("Turns off every active Sandbox Toy cleanly."),
            ],
        )
        .key("sandbox_toys")
    }

    pub fn prop_spawner_page(&self) -> Page {
        let tracked = self.spawned.borrow().len();
        let mut rows = alloc::vec![
            Row::action("Spawn Custom Prop (Name or 0xHash)")
                .id("prop_custom")
                .detail("INPUT")
                .description("Enter any prop model name (MM3-64) or 64-bit 0xHash."),
            Row::submenu("Saved Prop Sets (Save / Load / Delete)")
                .id("prop_sets")
                .detail(format!("{tracked} active"))
                .description("Save nearby spawned props as a reusable prop set in persistent storage."),
            Row::action("Delete Last Spawned Prop")
                .id("prop_del_last")
                .detail(format!("{tracked}/{MAX_TRACKED_PROPS}")),
            Row::action("Delete All Spawned Props").id("prop_del_all"),
            Row::submenu("Search All 4,774 Human-Scale Props")
                .id("prop_all")
                .detail(format!("{}", PROPS.len()))
                .description("Curated human-scale object library across 19 categories (no giant shells)."),
        ];
        for &(label, _, count) in PROP_GROUPS.iter() {
            rows.push(Row::submenu(label).detail(format!("{count}")));
        }
        Page::new(PAGE_PROP_SPAWNER, "Object Spawner & Prop Sets", rows).key("prop_spawner")
    }

    fn build_prop_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_props.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, p) in PROPS.iter().enumerate() {
            if let Some(g) = self.prop_group_filter {
                if p.group != g {
                    continue;
                }
            }
            if !query.is_empty() && !ci_contains(p.name(), query) {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_props.push(i);
                let gl = PROP_GROUPS.get(p.group as usize).map(|&(l, _, _)| l).unwrap_or("Prop");
                rows.push(Row::action(p.name()).detail(gl));
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching props").id("none"));
        }
        rows
    }

    fn prop_sets_page(&mut self, g: &Game<'_>) -> Page {
        self.listed_sets = list_saved_prop_sets(g);
        let tracked = self.spawned.borrow().len();
        let mut rows = alloc::vec![Row::action("Save Current Spawned Props as Set")
            .id("ps_save_new")
            .detail(format!("{tracked} props"))
            .description("Saves all currently tracked spawned props relative to your position & heading.")];
        if self.listed_sets.is_empty() {
            rows.push(Row::action("No saved prop sets yet").id("none"));
        } else {
            for name in &self.listed_sets {
                let count = g
                    .store()
                    .get(&propset_key(name))
                    .map(|s| s.split(';').filter(|x| !x.is_empty()).count())
                    .unwrap_or(0);
                rows.push(Row::submenu(name.clone()).detail(format!("{count} props")));
            }
        }
        Page::new(PAGE_PROP_SETS, "Saved Prop Sets", rows).key("prop_sets")
    }

    fn sync_toys_task(&mut self, g: &Game<'_>) {
        let cfg = *self.toys.borrow();
        set_cheat_flags(g, cfg.explosive_ammo, cfg.fire_ammo);
        if cfg.any_ticking() && self.toys_task.is_none() {
            let t_rc = Rc::clone(&self.toys);
            let r_rc = Rc::clone(&self.runtime);
            self.toys_task = Some(g.every(33, move |g| {
                let c = *t_rc.borrow();
                let _ = toys_tick(g, &c, &mut r_rc.borrow_mut());
                Ok(Flow::Continue)
            }));
        } else if !cfg.any_ticking() {
            if let Some(id) = self.toys_task.take() {
                g.cancel(id);
            }
            let mut rt = self.runtime.borrow_mut();
            if rt.slowmo_engaged {
                rt.slowmo_engaged = false;
                let _ = g.set_slow_motion(None);
            }
            rt.grabbed_entity = None;
        }
    }

    pub fn stand_down(&mut self, g: &Game<'_>) {
        *self.toys.borrow_mut() = ToysConfig::default();
        self.sync_toys_task(g);
        let _ = g.clear_help_text();
    }

    pub fn selected(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str) -> Result<()> {
        match (page, id) {
            (PAGE_SANDBOX_TOYS, "launch_once") => {
                let n = trigger_launch_nearby_vehicles(g)?;
                let _ = g.notify(&format!("Launched {n} nearby vehicle(s)!"));
            }
            (PAGE_SANDBOX_TOYS, "emp_blast") => {
                let n = trigger_emp_blast(g)?;
                let _ = g.notify(&format!("EMP Blast disabled {n} nearby vehicle(s)!"));
            }
            (PAGE_SANDBOX_TOYS, "toys_disable_all") => {
                self.stand_down(g);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(self.toys_page().rows);
                }
                let _ = g.notify("All 17 Sandbox Toys disabled");
            }

            (PAGE_PROP_SPAWNER, "prop_custom") => {
                let sp = Rc::clone(&self.spawned);
                menu.close();
                g.ask_text("Prop Model Name or 0xHash", "", move |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let Some((hash, label)) = crate::data::parse_model_or_name(&raw) else {
                        let _ = g.notify("Invalid prop name or 0xHash");
                        return Ok(());
                    };
                    spawn_tracked_prop(g, Model::from_hash(hash), String::from(label), &sp)
                })?;
            }
            (PAGE_PROP_SPAWNER, "prop_sets") => {
                let pg = self.prop_sets_page(g);
                menu.push(pg);
            }
            (PAGE_PROP_SPAWNER, "prop_del_last") => {
                if let Some(rec) = self.spawned.borrow_mut().pop() {
                    if let Ok(ent) = g.entity_from_handle(rec.handle) {
                        let _ = ent.delete();
                    }
                    let _ = g.notify(&format!("Deleted prop: {}", rec.name));
                } else {
                    let _ = g.notify("No spawned props tracked");
                }
            }
            (PAGE_PROP_SPAWNER, "prop_del_all") => {
                let all: Vec<_> = self.spawned.borrow_mut().drain(..).collect();
                let mut n = 0usize;
                for rec in all {
                    if let Ok(ent) = g.entity_from_handle(rec.handle) {
                        if ent.delete().is_ok() {
                            n += 1;
                        }
                    }
                }
                let _ = g.notify(&format!("Deleted {n} spawned prop(s)"));
            }
            (PAGE_PROP_SPAWNER, "prop_all") => {
                self.prop_group_filter = None;
                let rows = self.build_prop_rows("");
                menu.push(
                    Page::new(PAGE_PROP_LIST, "All 4,774 Human-Scale Props", rows)
                        .with_search()
                        .key("prop_all_list"),
                );
            }

            (PAGE_PROP_SETS, "ps_save_new") => {
                let sp = Rc::clone(&self.spawned);
                menu.close();
                g.ask_text("Name This Prop Set", "my_set", move |g, input| {
                    let Some(raw) = input else { return Ok(()) };
                    let clean: String = raw
                        .trim()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == ' ')
                        .collect();
                    if clean.is_empty() {
                        let _ = g.notify("Prop set name cannot be empty");
                        return Ok(());
                    }
                    let n = save_current_props_as_set(g, &clean, &sp.borrow())?;
                    if n == 0 {
                        let _ = g.notify("Spawn at least one prop first before saving a set");
                    } else {
                        let _ = g.notify(&format!("Saved prop set '{clean}' ({n} props)"));
                    }
                    Ok(())
                })?;
            }

            (PAGE_PROP_SET_DETAIL, "ps_spawn") => {
                let n = spawn_saved_prop_set(g, &self.selected_set, &self.spawned)?;
                let _ = g.notify(&format!("Spawned '{0}' ({n} prop(s) placed)", self.selected_set));
                menu.close();
            }
            (PAGE_PROP_SET_DETAIL, "ps_delete") => {
                let _ = g.store().remove(&propset_key(&self.selected_set));
                let mut idx = list_saved_prop_sets(g);
                idx.retain(|s| s != &self.selected_set);
                save_prop_set_index(g, &idx);
                let _ = g.notify(&format!("Deleted prop set '{}'", self.selected_set));
                menu.close();
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
        match page {
            PAGE_PROP_SPAWNER => {
                if let Some(gi) = row.checked_sub(5) {
                    if let Some(&(label, _, _)) = PROP_GROUPS.get(gi) {
                        self.prop_group_filter = Some(gi as u8);
                        let rows = self.build_prop_rows("");
                        menu.push(
                            Page::new(PAGE_PROP_LIST, label, rows)
                                .with_search()
                                .key("prop_grp_list"),
                        );
                    }
                }
            }
            PAGE_PROP_LIST => {
                if let Some(&idx) = self.listed_props.get(row) {
                    let p = &PROPS[idx];
                    spawn_tracked_prop(g, Model::from_hash(p.hash), String::from(p.name()), &self.spawned)?;
                }
            }
            PAGE_PROP_SETS => {
                if let Some(si) = row.checked_sub(1) {
                    if let Some(name) = self.listed_sets.get(si).cloned() {
                        self.selected_set = name.clone();
                        menu.push(
                            Page::new(
                                PAGE_PROP_SET_DETAIL,
                                format!("Prop Set: {name}"),
                                alloc::vec![
                                    Row::action("Spawn Prop Set Here").id("ps_spawn").detail("SPAWN"),
                                    Row::action("Delete Saved Prop Set").id("ps_delete").detail("DELETE"),
                                ],
                            )
                            .key("prop_set_detail"),
                        );
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn search(&mut self, menu: &mut Menu, page: u32, text: &str) -> Result<()> {
        if page == PAGE_PROP_LIST {
            let rows = self.build_prop_rows(text);
            if let Some(p) = menu.page_mut() {
                p.set_rows(rows);
            }
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        if page != PAGE_SANDBOX_TOYS {
            return Ok(());
        }
        {
            let mut t = self.toys.borrow_mut();
            match id {
                "super_jump" => t.super_jump = on,
                "explosive_melee" => t.explosive_melee = on,
                "explosive_ammo" => t.explosive_ammo = on,
                "fire_ammo" => t.fire_ammo = on,
                "forcefield" => t.forcefield = on,
                "veh_magnet" => t.veh_magnet = on,
                "gravity_gun" => t.gravity_gun = on,
                "launch_pulse" => t.launch_pulse = on,
                "meteor_shower" => t.meteor_shower = on,
                "black_hole" => t.black_hole = on,
                "speedometer" => {
                    t.speedometer = on;
                    if !on {
                        let _ = g.clear_help_text();
                    }
                }
                "rainbow_car" => t.rainbow_car = on,
                "super_brake" => t.super_brake = on,
                "veh_jump" => t.veh_jump = on,
                "slowmo_aim" => t.slowmo_aim = on,
                "chaos_riot" => t.chaos_riot = on,
                _ => return Ok(()),
            }
        }
        self.sync_toys_task(g);
        let _ = g.notify(&format!("Sandbox Toy ({id}): {}", if on { "ON" } else { "OFF" }));
        Ok(())
    }
}
