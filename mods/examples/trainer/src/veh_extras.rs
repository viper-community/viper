//! Vehicle extras: 409-vehicle catalog (329 base + 80 factory presets incl. 73 Police, Service &
//! Military presets), Spawn by Name / 0xHash (`ask_text`), and Handling / Drift / Stance tuning.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::ptr;

use viper::commands::Args;
use viper::menu::{Menu, Page, Row, RowValue};
use viper::{Error, Flow, Game, Model, Result, ScriptHandle, TaskId, Vec3};

use crate::data::ci_contains;
use crate::data::vehicles::{
    VehBaseRec, VehPresetRec, BASE_VEHICLES, CAT_EMERGENCY, CAT_MILITARY, CAT_SERVICE, VEH_CATS,
    VEH_PRESETS,
};

pub const PAGE_VEH_CATALOG_CATS: u32 = 300;
pub const PAGE_VEH_CATALOG_LIST: u32 = 301;
pub const PAGE_VEH_HANDLING: u32 = 302;

const MAX_DISPLAY_ROWS: usize = 160;

// Verified GTA VI 1.0.2.1 vehicle native hashes.
const HASH_APPLY_VEHICLE_PRESET_BY_HASH: u64 = 0x6641_A3E9_5C5A_9BCF;
const HASH_SET_VEHICLE_MOD_ADD: u64 = 0xF8D9_720A_B963_3C40;
const HASH_SET_VEHICLE_REDUCE_GRIP: u64 = 0x1196_3553_6CC8_6D8E;
const HASH_SET_VEHICLE_BRAKE: u64 = 0xA1F1_DEE0_AEDB_D5CF;
const HASH_SET_VEHICLE_GRAVITY: u64 = 0x588A_DBCC_60B3_3179;
const HASH_SET_NITROUS_LEVEL: u64 = 0xF860_8BD9_6BB7_A1E7;
const HASH_OVERRIDE_NITROUS_CAPACITY: u64 = 0x2004_0CD6_E831_8D64;
const HASH_SET_PETROL_LEVEL_FRACTION: u64 = 0x27AF_2B2C_B362_AC7B;
const HASH_SET_MIN_PETROL_LEVEL_FRACTION: u64 = 0x6B5A_E56C_DDA2_D72A;

// Verified 1.0.2.1 wheel-rig RVAs for per-instance suspension stance height.
const RVA_VEH_C32_GET: usize = 0x0515_D910;
const RVA_VEH_WHEEL_GET: usize = 0x0552_ACC0;
const RVA_WHEEL_HEIGHT_SET: usize = 0x024F_1DD0;
const RVA_WHEEL_VISUAL_H: usize = 0x053D_5CF0;

const FOUR_WHEEL_IDS: [u32; 4] = [30, 31, 32, 33];

#[derive(Clone, Copy)]
pub enum CatalogPick {
    Base(usize),
    Preset(usize),
}

#[derive(Clone, Copy)]
enum CatFilter {
    PoliceServiceMilitary,
    AllPresets,
    AllCombined,
    Category(u8),
}

#[derive(Clone, Copy)]
struct HandlingPreset {
    name: &'static str,
    drift: bool,
    traction: f32,
    power: f32,
    stance_mm: i32,
    gravity: f32,
    brake: f32,
}

const HANDLING_PRESETS: [HandlingPreset; 6] = [
    HandlingPreset { name: "Stock", drift: false, traction: 1.0, power: 1.0, stance_mm: 0, gravity: 1.0, brake: 1.0 },
    HandlingPreset { name: "Street Drift", drift: true, traction: 0.5, power: 1.5, stance_mm: -40, gravity: 1.0, brake: 1.25 },
    HandlingPreset { name: "Slammed Stance", drift: false, traction: 1.25, power: 1.0, stance_mm: -95, gravity: 1.0, brake: 1.0 },
    HandlingPreset { name: "Track Grip", drift: false, traction: 2.0, power: 1.75, stance_mm: -30, gravity: 1.2, brake: 1.75 },
    HandlingPreset { name: "Drag Rocket", drift: false, traction: 2.25, power: 3.5, stance_mm: -20, gravity: 1.1, brake: 2.0 },
    HandlingPreset { name: "Lifted Off-Road", drift: false, traction: 1.5, power: 1.5, stance_mm: 90, gravity: 1.0, brake: 1.25 },
];

#[derive(Clone, Copy)]
pub struct HandlingConfig {
    pub preset_idx: usize,
    pub drift_mode: bool,
    pub traction_mult: f32,
    pub power_mult: f32,
    pub stance_mm: i32,
    pub gravity_scale: f32,
    pub brake_strength: f32,
    pub inf_nitrous: bool,
    pub inf_fuel: bool,
}

impl Default for HandlingConfig {
    fn default() -> Self {
        Self {
            preset_idx: 0,
            drift_mode: false,
            traction_mult: 1.0,
            power_mult: 1.0,
            stance_mm: 0,
            gravity_scale: 1.0,
            brake_strength: 1.0,
            inf_nitrous: false,
            inf_fuel: false,
        }
    }
}

impl HandlingConfig {
    pub fn is_active(&self) -> bool {
        self.drift_mode
            || (self.traction_mult - 1.0).abs() > 0.01
            || (self.power_mult - 1.0).abs() > 0.01
            || self.stance_mm != 0
            || (self.gravity_scale - 1.0).abs() > 0.01
            || (self.brake_strength - 1.0).abs() > 0.01
            || self.inf_nitrous
            || self.inf_fuel
    }
}

#[derive(Default)]
struct StanceBaseline {
    veh_addr: usize,
    stock_h: [f32; 4],
    applied_mm: i32,
    valid: bool,
}

pub struct VehExtras {
    filter: CatFilter,
    listed: Vec<CatalogPick>,
    pub handling: Rc<RefCell<HandlingConfig>>,
    stance: Rc<RefCell<StanceBaseline>>,
    handling_task: Option<TaskId>,
}

impl Default for VehExtras {
    fn default() -> Self {
        Self {
            filter: CatFilter::PoliceServiceMilitary,
            listed: Vec::new(),
            handling: Rc::new(RefCell::new(HandlingConfig::default())),
            stance: Rc::new(RefCell::new(StanceBaseline::default())),
            handling_task: None,
        }
    }
}

#[inline]
fn plausible(p: usize) -> bool {
    p >= 0x1_0000 && p < 0x0000_7FFF_FFFF_FFFF
}

fn verify_stance_prologues(base: usize) -> bool {
    const SIG_C32: [u8; 8] = [0x89, 0xC8, 0x25, 0x00, 0x00, 0x3E, 0x00, 0x3D];
    const SIG_WHEEL: [u8; 8] = [0x41, 0x89, 0xD0, 0x41, 0x8D, 0x40, 0xE2, 0x83];
    const SIG_HEIGHT: [u8; 8] = [0xC5, 0xFA, 0x11, 0x49, 0x48, 0xE9, 0xE6, 0xFC];
    const SIG_VISUAL: [u8; 8] = [0x56, 0x48, 0x83, 0xEC, 0x40, 0xC5, 0xF8, 0x29];
    if !plausible(base) {
        return false;
    }
    unsafe {
        let eq = |rva: usize, sig: &[u8; 8]| -> bool {
            let p = base.wrapping_add(rva) as *const u8;
            for i in 0..8 {
                if ptr::read_volatile(p.add(i)) != sig[i] {
                    return false;
                }
            }
            true
        };
        eq(RVA_VEH_C32_GET, &SIG_C32)
            && eq(RVA_VEH_WHEEL_GET, &SIG_WHEEL)
            && eq(RVA_WHEEL_HEIGHT_SET, &SIG_HEIGHT)
            && eq(RVA_WHEEL_VISUAL_H, &SIG_VISUAL)
    }
}

fn apply_stance_height_to_veh(veh_addr: usize, delta_mm: i32, baseline: &mut StanceBaseline) {
    let base = viper::hooks::game_base();
    if !verify_stance_prologues(base) || !plausible(veh_addr) {
        return;
    }
    if baseline.valid && baseline.veh_addr == veh_addr && baseline.applied_mm == delta_mm {
        return;
    }
    unsafe {
        let ecs_handle = ptr::read_unaligned((veh_addr + 0x9C) as *const u32);
        if ecs_handle == 0 {
            return;
        }
        let get_c32: extern "C" fn(u32) -> usize = core::mem::transmute(base + RVA_VEH_C32_GET);
        let c32 = get_c32(ecs_handle);
        if !plausible(c32) {
            return;
        }
        let wheel_count = ptr::read_unaligned((c32 + 0x94) as *const u32);
        let c32_flags = ptr::read_unaligned((c32 + 0x10) as *const u32);
        if wheel_count != 4 || (c32_flags & 1) != 0 {
            return;
        }
        let get_wheel: extern "C" fn(usize, u32) -> usize =
            core::mem::transmute(base + RVA_VEH_WHEEL_GET);
        let set_runtime_h: extern "C" fn(usize, f32) =
            core::mem::transmute(base + RVA_WHEEL_HEIGHT_SET);
        let set_visual_h: extern "C" fn(usize, f32) =
            core::mem::transmute(base + RVA_WHEEL_VISUAL_H);

        let mut wheels = [0usize; 4];
        let mut runtimes = [0usize; 4];
        let mut infos = [0usize; 4];
        let mut orig_h = [0.0f32; 4];
        for i in 0..4 {
            let w = get_wheel(c32, FOUR_WHEEL_IDS[i]);
            if !plausible(w) {
                return;
            }
            let owner = ptr::read_unaligned((w + 0x1160) as *const usize);
            let runtime = ptr::read_unaligned((w + 0x1180) as *const usize);
            if owner != veh_addr || !plausible(runtime) {
                return;
            }
            let info = ptr::read_unaligned((runtime + 0x08) as *const usize);
            let h = ptr::read_unaligned((runtime + 0x48) as *const f32);
            if !plausible(info) || !h.is_finite() || h.abs() > 1.0 {
                return;
            }
            wheels[i] = w;
            runtimes[i] = runtime;
            infos[i] = info;
            orig_h[i] = h;
        }

        if !baseline.valid || baseline.veh_addr != veh_addr {
            baseline.veh_addr = veh_addr;
            baseline.stock_h = orig_h;
            baseline.applied_mm = 0;
            baseline.valid = true;
        }

        let delta_m = (delta_mm.clamp(-120, 120) as f32) * 0.001;
        for i in 0..4 {
            let target = (baseline.stock_h[i] + delta_m).clamp(-1.0, 1.0);
            let authored = ptr::read_unaligned((infos[i] + 0x9C) as *const f32);
            let secondary = ptr::read_unaligned((runtimes[i] + 0x4C) as *const f32);
            if !authored.is_finite() || !secondary.is_finite() {
                continue;
            }
            let visual_total = authored + target + secondary;
            if visual_total.is_finite() {
                set_runtime_h(runtimes[i], target);
                set_visual_h(wheels[i] + 0xC00, visual_total);
            }
        }
        baseline.applied_mm = delta_mm;
    }
}

fn handling_tick(
    g: &Game<'_>,
    cfg: &HandlingConfig,
    stance: &mut StanceBaseline,
    last_top_speed_veh: &mut Option<ScriptHandle>,
) -> Result<()> {
    let me = g.player()?;
    let Some(car) = me.vehicle()? else {
        return Ok(());
    };
    let h = car.handle()?;

    // Drift Mode (SET_VEHICLE_REDUCE_GRIP)
    unsafe {
        let mut a = Args::new();
        a.handle(h).bool(cfg.drift_mode);
        let _ = g.call_by_hash(HASH_SET_VEHICLE_REDUCE_GRIP, &a, 0);
    }

    // Power / Acceleration Multiplier
    if (cfg.power_mult - 1.0).abs() > 0.01 {
        let _ = car.set_cheat_power(cfg.power_mult.clamp(1.0, 50.0));
        let pct = ((cfg.power_mult - 1.0) * 35.0).clamp(-50.0, 100.0);
        if *last_top_speed_veh != Some(h) {
            if car.set_power_percent(pct).is_ok() {
                *last_top_speed_veh = Some(h);
            }
        }
    }

    // Brake Strength (boost deceleration when braking)
    if (cfg.brake_strength - 1.0).abs() > 0.01 {
        let brake_in = viper::controls::value(g, viper::controls::Control::named("INPUT_VEH_BRAKE"));
        if brake_in > 0.15 {
            unsafe {
                let mut a = Args::new();
                a.handle(h).f32((brake_in * cfg.brake_strength).clamp(0.0, 3.0));
                let _ = g.call_by_hash(HASH_SET_VEHICLE_BRAKE, &a, 0);
            }
            if cfg.brake_strength > 1.25 {
                if let Ok(v) = car.velocity() {
                    let damp = (1.0 - 0.03 * (cfg.brake_strength - 1.0) * brake_in).clamp(0.75, 1.0);
                    let _ = car.set_velocity(Vec3::new(v.x * damp, v.y * damp, v.z));
                }
            }
        }
    }

    // Traction / Downforce Multiplier (subtle downward stickiness proportional to speed)
    if (cfg.traction_mult - 1.0).abs() > 0.01 {
        if let Ok(v) = car.velocity() {
            let horiz_sq = v.x * v.x + v.y * v.y;
            if horiz_sq > 16.0 {
                let extra_down = (cfg.traction_mult - 1.0) * 0.18;
                let nz = (v.z - extra_down).clamp(-40.0, 40.0);
                let _ = car.set_velocity(Vec3::new(v.x, v.y, nz));
            }
        }
    }

    // Gravity Scale (0.0 = zero-G, 1.0 = normal, 2.0 = heavy)
    if (cfg.gravity_scale - 1.0).abs() > 0.01 {
        let use_native_grav = cfg.gravity_scale >= 0.95;
        unsafe {
            let mut a = Args::new();
            a.handle(h).bool(use_native_grav);
            let _ = g.call_by_hash(HASH_SET_VEHICLE_GRAVITY, &a, 0);
        }
        if !use_native_grav {
            if let Ok(v) = car.velocity() {
                // Calibrated per-tick (~33ms) gravity compensation: 9.8 * scale * 0.033
                let dz = -9.8 * cfg.gravity_scale.clamp(0.0, 2.0) * 0.033;
                let _ = car.set_velocity(Vec3::new(v.x, v.y, (v.z + dz).clamp(-80.0, 80.0)));
            }
        } else if cfg.gravity_scale > 1.05 {
            if let Ok(v) = car.velocity() {
                let extra_dz = -9.8 * (cfg.gravity_scale - 1.0) * 0.033;
                let _ = car.set_velocity(Vec3::new(v.x, v.y, (v.z + extra_dz).clamp(-80.0, 80.0)));
            }
        }
    }

    // Suspension / Stance Height Offset
    if cfg.stance_mm != 0 || (stance.valid && stance.applied_mm != 0) {
        apply_stance_height_to_veh(car.address(), cfg.stance_mm, stance);
    }

    // Infinite Nitrous
    if cfg.inf_nitrous {
        unsafe {
            let mut a1 = Args::new();
            a1.handle(h).f32(100.0);
            let _ = g.call_by_hash(HASH_OVERRIDE_NITROUS_CAPACITY, &a1, 0);
            let mut a2 = Args::new();
            a2.handle(h).f32(1.0);
            let _ = g.call_by_hash(HASH_SET_NITROUS_LEVEL, &a2, 0);
        }
    }

    // Infinite Fuel
    if cfg.inf_fuel {
        unsafe {
            let mut a1 = Args::new();
            a1.handle(h).f32(1.0);
            let _ = g.call_by_hash(HASH_SET_PETROL_LEVEL_FRACTION, &a1, 0);
            let mut a2 = Args::new();
            a2.handle(h).f32(1.0);
            let _ = g.call_by_hash(HASH_SET_MIN_PETROL_LEVEL_FRACTION, &a2, 0);
        }
    }

    Ok(())
}

/// Spawns a vehicle model and optionally applies a 1.0.2.1 factory preset hash (Police, Service,
/// Military, etc.) with body-piece preservation for Stockade & Black Tempesta presets.
pub fn spawn_vehicle_with_preset(
    g: &Game<'_>,
    model: Model,
    preset_hash: Option<u32>,
    warp: bool,
    display_name: String,
) -> Result<()> {
    let spawned: Rc<Cell<Option<ScriptHandle>>> = Rc::new(Cell::new(None));
    let spawned_in = Rc::clone(&spawned);
    let driving: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let seq = crate::request_ahead(
        g.sequence("viper/spawn_veh_preset"),
        model,
        6.0,
        7.0,
        Rc::clone(&spawned),
        Rc::clone(&driving),
    );
    seq.then(move |g| {
            let car = spawned_in.get().and_then(|h| g.vehicle_from_handle(h)).ok_or(Error::NotFound)?;
            let h = car.entity().handle().ok();
            let _ = car.reset_alpha();
            let _ = car.repair();
            let _ = car.unlock_no_key();
            let _ = car.set_engine_on(true, true, false);
            if let (Some(vh), Some(ph)) = (h, preset_hash) {
                apply_preset_hash(g, vh, ph);
            }
            Ok(())
        })
        .wait(400)
        .then(move |g| {
            let car = spawned
                .get()
                .and_then(|h| g.vehicle_from_handle(h))
                .ok_or(Error::NotFound)?;
            if let (Ok(vh), Some(ph)) = (car.handle(), preset_hash) {
                apply_preset_hash(g, vh, ph);
            }
            let _ = car.repair();
            let _ = car.flip_upright();
            let _ = car.reset_alpha();
            let _ = car.set_engine_on(true, true, false);
            let _ = car.unlock_no_key();
            if warp && !driving.get() {
                let _ = g.player()?.enter(&car);
            }
            let _ = g.notify(&format!("Spawned {display_name}"));
            Ok(())
        })
        .start();
    Ok(())
}

fn apply_preset_hash(g: &Game<'_>, veh: ScriptHandle, preset: u32) {
    unsafe {
        let mut a = Args::new();
        a.handle(veh).u32(preset);
        let _ = g.call_by_hash(HASH_APPLY_VEHICLE_PRESET_BY_HASH, &a, 0);
        // Preserve body pieces omitted by Stockade / Black Tempesta factory kits.
        if preset == 0x526B_C3A0 || preset == 0x6459_677B {
            const STOCKADE_PARTS: [u32; 11] = [
                0xD4F4_F125, 0x8820_1601, 0xF4E5_9FE4, 0x44FD_5428, 0x4115_8B4C, 0x720D_918D,
                0xF53E_76AD, 0xBE10_1AAD, 0xE2FF_D230, 0x004D_ED54, 0x7633_AF9D,
            ];
            for &part in &STOCKADE_PARTS {
                let mut pa = Args::new();
                pa.handle(veh).u32(part).bool(false);
                let _ = g.call_by_hash(HASH_SET_VEHICLE_MOD_ADD, &pa, 0);
            }
        } else if preset == 0x691E_2C3B {
            for &part in &[0x5CB3_6189u32, 0xF459_4156u32] {
                let mut pa = Args::new();
                pa.handle(veh).u32(part).bool(false);
                let _ = g.call_by_hash(HASH_SET_VEHICLE_MOD_ADD, &pa, 0);
            }
        }
    }
}

/// Opens an `ask_text` prompt to spawn any vehicle by model name (e.g. `buffalo6`, `polmav`,
/// `rhino`) or 64-bit `0xHash`.
pub fn prompt_spawn_by_name_or_hash(g: &Game<'_>, warp: bool) -> Result<()> {
    g.ask_text("Spawn Vehicle (Name or 0xHash)", "", move |g, input| {
        let Some(raw) = input else { return Ok(()) };
        let t = raw.trim();
        if t.is_empty() {
            return Ok(());
        }
        // Check exact preset or base vehicle catalog match first.
        if let Some(p) = VEH_PRESETS
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(t))
        {
            return spawn_vehicle_with_preset(
                g,
                Model::from_hash(p.base_hash),
                Some(p.preset_hash),
                warp,
                String::from(p.name()),
            );
        }
        if let Some(b) = BASE_VEHICLES
            .iter()
            .find(|b| b.model().eq_ignore_ascii_case(t) || b.name().eq_ignore_ascii_case(t))
        {
            return spawn_vehicle_with_preset(
                g,
                Model::from_hash(b.hash),
                None,
                warp,
                String::from(b.name()),
            );
        }
        let Some((hash, label)) = crate::data::parse_model_or_name(t) else {
            let _ = g.notify("Invalid vehicle name or 0xHash");
            return Ok(());
        };
        let model = Model::from_hash(hash);
        if !viper::commands::is_model_valid(g, model) {
            let _ = g.notify(&format!("Unknown model: {label} (0x{hash:016X})"));
            return Ok(());
        }
        spawn_vehicle_with_preset(g, model, None, warp, String::from(label))
    })
}

impl VehExtras {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_VEH_CATALOG_CATS..=PAGE_VEH_HANDLING).contains(&page)
    }

    pub fn catalog_cats_page(&self) -> Page {
        let psm_count = VEH_PRESETS.iter().filter(|p| p.is_psm != 0).count();
        let mut rows = alloc::vec![
            Row::submenu("Police, Service & Military Presets")
                .id("cat_psm")
                .detail(format!("{psm_count}"))
                .description("All 73 verified Police, Ambulance, Coast Guard, Taxi & Military vehicle presets."),
            Row::submenu("All Factory Presets")
                .id("cat_presets_all")
                .detail(format!("{}", VEH_PRESETS.len()))
                .description("All 80 verified factory kit presets (Police, Military, Service, Wrapped, Gruppe Sechs)."),
            Row::submenu("All 409 Vehicles (Searchable)")
                .id("cat_all_409")
                .detail(format!("{}", BASE_VEHICLES.len() + VEH_PRESETS.len()))
                .description("Complete 329 base models + 80 presets across all 25 categories."),
        ];
        for (i, &label) in VEH_CATS.iter().enumerate() {
            let c = i as u8;
            let count = BASE_VEHICLES.iter().filter(|v| v.cat == c).count()
                + VEH_PRESETS.iter().filter(|p| p.cat == c).count();
            rows.push(
                Row::submenu(label)
                    .detail(format!("{count}"))
                    .description(format!("Browse {label} models and presets.")),
            );
        }
        Page::new(PAGE_VEH_CATALOG_CATS, "Full Vehicle Catalog (409)", rows).key("veh_catalog_cats")
    }

    fn build_catalog_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed.clear();
        let mut rows = Vec::new();
        let mut total_matches = 0usize;

        let include_preset = |p: &VehPresetRec, filter: CatFilter| -> bool {
            match filter {
                CatFilter::PoliceServiceMilitary => p.is_psm != 0,
                CatFilter::AllPresets | CatFilter::AllCombined => true,
                CatFilter::Category(c) => p.cat == c,
            }
        };
        let include_base = |b: &VehBaseRec, filter: CatFilter| -> bool {
            match filter {
                CatFilter::PoliceServiceMilitary | CatFilter::AllPresets => false,
                CatFilter::AllCombined => true,
                CatFilter::Category(c) => b.cat == c,
            }
        };

        for (i, p) in VEH_PRESETS.iter().enumerate() {
            if !include_preset(p, self.filter) {
                continue;
            }
            if !query.is_empty() && !ci_contains(p.name(), query) && !ci_contains(p.model(), query) {
                continue;
            }
            total_matches += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed.push(CatalogPick::Preset(i));
                rows.push(Row::action(p.name()).detail(format!("PRESET {}", p.model())));
            }
        }
        for (i, b) in BASE_VEHICLES.iter().enumerate() {
            if !include_base(b, self.filter) {
                continue;
            }
            if !query.is_empty() && !ci_contains(b.name(), query) && !ci_contains(b.model(), query) {
                continue;
            }
            total_matches += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed.push(CatalogPick::Base(i));
                rows.push(Row::action(b.name()).detail(b.model()));
            }
        }

        if total_matches > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total_matches - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching vehicles").id("none"));
        }
        rows
    }

    pub fn handling_page(&self) -> Page {
        let cfg = *self.handling.borrow();
        let presets: Vec<String> = HANDLING_PRESETS.iter().map(|p| String::from(p.name)).collect();
        Page::new(
            PAGE_VEH_HANDLING,
            "Handling / Drift / Stance",
            alloc::vec![
                Row::list("Handling Preset", presets, cfg.preset_idx)
                    .id("preset")
                    .no_remember()
                    .description("Quick preset: Stock, Street Drift, Slammed Stance, Track Grip, Drag Rocket, Lifted Off-Road."),
                Row::toggle("Drift Mode (Low Grip)", cfg.drift_mode)
                    .id("drift")
                    .description("Reduces tire grip for smooth drifting via SET_VEHICLE_REDUCE_GRIP."),
                Row::float("Traction / Downforce", f64::from(cfg.traction_mult), 0.25, 3.0, 0.25)
                    .id("traction")
                    .detail("x")
                    .description("Scales aerodynamic downforce / road grip (1.0x = stock)."),
                Row::float("Acceleration / Power", f64::from(cfg.power_mult), 0.5, 5.0, 0.25)
                    .id("power")
                    .detail("x")
                    .description("Engine torque and top speed multiplier (1.0x = stock)."),
                Row::int("Suspension / Stance Height", i64::from(cfg.stance_mm), -120, 120, 10)
                    .id("stance")
                    .detail("mm")
                    .description("Per-instance 4-wheel suspension height offset (-120 slammed to +120 lifted)."),
                Row::float("Gravity Scale", f64::from(cfg.gravity_scale), 0.0, 2.0, 0.1)
                    .id("gravity")
                    .detail("x")
                    .description("Vehicle gravity multiplier (0.0 = zero-G, 1.0 = stock, 2.0 = heavy)."),
                Row::float("Brake Strength", f64::from(cfg.brake_strength), 0.5, 3.0, 0.25)
                    .id("brake")
                    .detail("x")
                    .description("Braking force multiplier (1.0x = stock)."),
                Row::toggle("Infinite Nitrous", cfg.inf_nitrous)
                    .id("inf_nitrous")
                    .description("Keeps vehicle nitrous topped up at 100%."),
                Row::toggle("Infinite Fuel", cfg.inf_fuel)
                    .id("inf_fuel")
                    .description("Locks vehicle petrol level at 100%."),
                Row::action("Reset Handling to Stock")
                    .id("reset_stock")
                    .description("Restores grip, power, gravity, brakes, and wheel suspension height to factory stock."),
            ],
        )
        .key("veh_handling")
    }

    fn sync_handling_task(&mut self, g: &Game<'_>) {
        let active = self.handling.borrow().is_active();
        if active && self.handling_task.is_none() {
            let cfg_rc = Rc::clone(&self.handling);
            let stance_rc = Rc::clone(&self.stance);
            let mut last_veh = None;
            self.handling_task = Some(g.every(33, move |g| {
                let cfg = *cfg_rc.borrow();
                let _ = handling_tick(g, &cfg, &mut stance_rc.borrow_mut(), &mut last_veh);
                Ok(Flow::Continue)
            }));
        } else if !active {
            if let Some(id) = self.handling_task.take() {
                g.cancel(id);
            }
            self.restore_vehicle_stock(g);
        }
    }

    fn restore_vehicle_stock(&mut self, g: &Game<'_>) {
        if let Ok(me) = g.player() {
            if let Ok(Some(car)) = me.vehicle() {
                if let Ok(h) = car.handle() {
                    unsafe {
                        let mut a = Args::new();
                        a.handle(h).bool(false);
                        let _ = g.call_by_hash(HASH_SET_VEHICLE_REDUCE_GRIP, &a, 0);
                        let mut a2 = Args::new();
                        a2.handle(h).bool(true);
                        let _ = g.call_by_hash(HASH_SET_VEHICLE_GRAVITY, &a2, 0);
                    }
                    let _ = car.set_power_percent(0.0);
                }
                let mut sb = self.stance.borrow_mut();
                if sb.valid && sb.applied_mm != 0 {
                    apply_stance_height_to_veh(car.address(), 0, &mut sb);
                }
            }
        }
    }

    pub fn stand_down(&mut self, g: &Game<'_>) {
        *self.handling.borrow_mut() = HandlingConfig::default();
        if let Some(id) = self.handling_task.take() {
            g.cancel(id);
        }
        self.restore_vehicle_stock(g);
    }

    pub fn selected(
        &mut self,
        g: &Game<'_>,
        menu: &mut Menu,
        page: u32,
        id: &str,
    ) -> Result<()> {
        match (page, id) {
            (PAGE_VEH_CATALOG_CATS, "cat_psm") => {
                self.filter = CatFilter::PoliceServiceMilitary;
                let rows = self.build_catalog_rows("");
                menu.push(
                    Page::new(PAGE_VEH_CATALOG_LIST, "Police, Service & Military (73)", rows)
                        .with_search()
                        .key("veh_psm_list"),
                );
            }
            (PAGE_VEH_CATALOG_CATS, "cat_presets_all") => {
                self.filter = CatFilter::AllPresets;
                let rows = self.build_catalog_rows("");
                menu.push(
                    Page::new(PAGE_VEH_CATALOG_LIST, "All Factory Presets (80)", rows)
                        .with_search()
                        .key("veh_presets_list"),
                );
            }
            (PAGE_VEH_CATALOG_CATS, "cat_all_409") => {
                self.filter = CatFilter::AllCombined;
                let rows = self.build_catalog_rows("");
                menu.push(
                    Page::new(PAGE_VEH_CATALOG_LIST, "All 409 Vehicles", rows)
                        .with_search()
                        .key("veh_all409_list"),
                );
            }
            (PAGE_VEH_HANDLING, "reset_stock") => {
                self.stand_down(g);
                if let Some(p) = menu.page_mut() {
                    let fresh = self.handling_page();
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Vehicle handling restored to stock");
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(
        &mut self,
        g: &Game<'_>,
        menu: &mut Menu,
        page: u32,
        row: usize,
        warp: bool,
    ) -> Result<()> {
        match page {
            PAGE_VEH_CATALOG_CATS => {
                // First 3 rows have IDs; category rows start at index 3.
                if let Some(cat_idx) = row.checked_sub(3) {
                    if let Some(&title) = VEH_CATS.get(cat_idx) {
                        self.filter = CatFilter::Category(cat_idx as u8);
                        let rows = self.build_catalog_rows("");
                        menu.push(
                            Page::new(PAGE_VEH_CATALOG_LIST, title, rows)
                                .with_search()
                                .key("veh_cat_list"),
                        );
                    }
                }
            }
            PAGE_VEH_CATALOG_LIST => {
                if let Some(&pick) = self.listed.get(row) {
                    match pick {
                        CatalogPick::Base(i) => {
                            let b = &BASE_VEHICLES[i];
                            spawn_vehicle_with_preset(
                                g,
                                Model::from_hash(b.hash),
                                None,
                                warp,
                                String::from(b.name()),
                            )?;
                        }
                        CatalogPick::Preset(i) => {
                            let p = &VEH_PRESETS[i];
                            spawn_vehicle_with_preset(
                                g,
                                Model::from_hash(p.base_hash),
                                Some(p.preset_hash),
                                warp,
                                String::from(p.name()),
                            )?;
                        }
                    }
                    menu.close();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn search(&mut self, menu: &mut Menu, page: u32, text: &str) -> Result<()> {
        if page == PAGE_VEH_CATALOG_LIST {
            let rows = self.build_catalog_rows(text);
            if let Some(p) = menu.page_mut() {
                p.set_rows(rows);
            }
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        if page != PAGE_VEH_HANDLING {
            return Ok(());
        }
        {
            let mut cfg = self.handling.borrow_mut();
            match id {
                "drift" => cfg.drift_mode = on,
                "inf_nitrous" => cfg.inf_nitrous = on,
                "inf_fuel" => cfg.inf_fuel = on,
                _ => return Ok(()),
            }
        }
        self.sync_handling_task(g);
        let _ = g.notify(&format!("Handling {id}: {}", if on { "ON" } else { "OFF" }));
        Ok(())
    }

    pub fn changed(
        &mut self,
        g: &Game<'_>,
        menu: &mut Menu,
        page: u32,
        id: &str,
        value: RowValue,
    ) -> Result<()> {
        if page != PAGE_VEH_HANDLING {
            return Ok(());
        }
        match (id, value) {
            ("preset", RowValue::List(i)) => {
                if let Some(p) = HANDLING_PRESETS.get(i) {
                    {
                        let mut cfg = self.handling.borrow_mut();
                        cfg.preset_idx = i;
                        cfg.drift_mode = p.drift;
                        cfg.traction_mult = p.traction;
                        cfg.power_mult = p.power;
                        cfg.stance_mm = p.stance_mm;
                        cfg.gravity_scale = p.gravity;
                        cfg.brake_strength = p.brake;
                    }
                    self.sync_handling_task(g);
                    if let Some(pg) = menu.page_mut() {
                        let fresh = self.handling_page();
                        pg.set_rows(fresh.rows);
                    }
                    let _ = g.notify(&format!("Handling preset: {}", p.name));
                }
            }
            ("traction", RowValue::Float(v)) => {
                self.handling.borrow_mut().traction_mult = (v as f32).clamp(0.25, 3.0);
                self.sync_handling_task(g);
            }
            ("power", RowValue::Float(v)) => {
                self.handling.borrow_mut().power_mult = (v as f32).clamp(0.5, 5.0);
                self.sync_handling_task(g);
            }
            ("stance", RowValue::Int(v)) => {
                self.handling.borrow_mut().stance_mm = (v as i32).clamp(-120, 120);
                self.sync_handling_task(g);
            }
            ("gravity", RowValue::Float(v)) => {
                self.handling.borrow_mut().gravity_scale = (v as f32).clamp(0.0, 2.0);
                self.sync_handling_task(g);
            }
            ("brake", RowValue::Float(v)) => {
                self.handling.borrow_mut().brake_strength = (v as f32).clamp(0.5, 3.0);
                self.sync_handling_task(g);
            }
            _ => {}
        }
        Ok(())
    }

    pub fn psm_preset_count() -> usize {
        VEH_PRESETS
            .iter()
            .filter(|p| {
                p.cat == CAT_EMERGENCY || p.cat == CAT_MILITARY || p.cat == CAT_SERVICE
            })
            .count()
    }
}
