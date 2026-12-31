//! World extras: 2,757 verified Leonida POIs across 16 categories, Ocean Waves (Beaufort -1..12)
//! & Flood Leonida water height (-10..+100m), and 6-DoF Free-Cam / Photo Mode.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::commands::Args;
use viper::controls::{self, Control};
use viper::menu::{Menu, Page, Row, RowValue};
use viper::{Camera, CameraView, Flow, Game, Result, Rotation, TaskId, Vec3};

use crate::data::ci_contains;
use crate::data::pois::{POI_CATS, WORLD_POIS};

pub const PAGE_POI_CATS: u32 = 340;
pub const PAGE_POI_LIST: u32 = 341;
pub const PAGE_OCEAN_WATER: u32 = 342;
pub const PAGE_PHOTO_MODE: u32 = 343;

const MAX_DISPLAY_ROWS: usize = 160;

// Verified GTA VI 1.0.2.1 ocean / water / HUD / freeze native hashes.
const HASH_OVERRIDE_OCEAN_BEAUFORT_SCALE: u64 = 0x077E_C096_03F2_1411;
const HASH_SET_GLOBAL_WATER_HEIGHT_OFFSET: u64 = 0x0E6A_B096_03F2_1411;
const HASH_SET_HUD_ENABLED: u64 = 0xE517_4438_7071_BD00;
const HASH_FREEZE_ENTITY_POSITION: u64 = 0x294E_68AB_8261_0485;

// Leonida playable bounds (1.0.2.1 verified).
const LEONIDA_MIN_X: f32 = -10156.0;
const LEONIDA_MAX_X: f32 = 4712.0;
const LEONIDA_MIN_Y: f32 = -8500.0;
const LEONIDA_MAX_Y: f32 = 8500.0;

const SPEED_PRESETS: [(&str, f32); 4] = [
    ("Slow (0.35x)", 0.35),
    ("Normal (1.0x)", 1.0),
    ("Fast (2.25x)", 2.25),
    ("Turbo (4.5x)", 4.5),
];

const FLOOD_PRESETS: [(&str, i32); 6] = [
    ("Normal (0m)", 0),
    ("Low Tide (-5m)", -5),
    ("High Tide (+3m)", 3),
    ("Coastal Flood (+12m)", 12),
    ("Vice City Underwater (+28m)", 28),
    ("Apocalypse Flood (+65m)", 65),
];

#[derive(Clone, Copy)]
struct FreecamRuntime {
    active: bool,
    cam: Option<Camera>,
    view: CameraView,
    velocity: Vec3,
    speed_idx: usize,
    speed_mult: f32,
    fov_deg: f32,
    roll_deg: f32,
    freeze_world: bool,
    hide_hud: bool,
}

impl Default for FreecamRuntime {
    fn default() -> Self {
        Self {
            active: false,
            cam: None,
            view: CameraView {
                position: Vec3::ZERO,
                rotation: Rotation { pitch: 0.0, roll: 0.0, yaw: 0.0 },
                fov: 60.0,
            },
            velocity: Vec3::ZERO,
            speed_idx: 1,
            speed_mult: 1.0,
            fov_deg: 60.0,
            roll_deg: 0.0,
            freeze_world: false,
            hide_hud: false,
        }
    }
}

pub struct WorldExtras {
    poi_cat_filter: Option<u8>,
    listed_pois: Vec<usize>,
    beaufort_scale: i32,
    water_height_m: i32,
    freecam: Rc<RefCell<FreecamRuntime>>,
    freecam_task: Option<TaskId>,
}

impl Default for WorldExtras {
    fn default() -> Self {
        Self {
            poi_cat_filter: None,
            listed_pois: Vec::new(),
            beaufort_scale: -1,
            water_height_m: 0,
            freecam: Rc::new(RefCell::new(FreecamRuntime::default())),
            freecam_task: None,
        }
    }
}

fn deadzone(raw: f32) -> f32 {
    let c = raw.clamp(-1.0, 1.0);
    let m = c.abs();
    if m <= 0.16 {
        return 0.0;
    }
    let n = (m - 0.16) / 0.84;
    let curved = n * (0.45 + 0.55 * n * n);
    if c < 0.0 { -curved } else { curved }
}

fn apply_beaufort(g: &Game<'_>, scale: i32) {
    unsafe {
        let mut a = Args::new();
        if scale < 0 {
            a.i32(0).bool(false);
        } else {
            a.i32(scale.clamp(0, 12)).bool(true);
        }
        let _ = g.call_by_hash(HASH_OVERRIDE_OCEAN_BEAUFORT_SCALE, &a, 0);
    }
}

fn apply_water_height(g: &Game<'_>, meters: i32) {
    let clamped = (meters.clamp(-10, 100)) as f32;
    unsafe {
        let mut a = Args::new();
        a.f32(clamped);
        let _ = g.call_by_hash(HASH_SET_GLOBAL_WATER_HEIGHT_OFFSET, &a, 0);
    }
}

fn apply_hud_hidden(g: &Game<'_>, hidden: bool) {
    unsafe {
        let mut a = Args::new();
        a.bool(!hidden);
        let _ = g.call_by_hash(HASH_SET_HUD_ENABLED, &a, 0);
    }
}

fn set_player_frozen(g: &Game<'_>, frozen: bool) {
    if let Ok(me) = g.player() {
        if let Ok(h) = me.entity().handle() {
            unsafe {
                let mut a = Args::new();
                a.handle(h).bool(frozen);
                let _ = g.call_by_hash(HASH_FREEZE_ENTITY_POSITION, &a, 0);
            }
        }
    }
}

fn freecam_tick(g: &Game<'_>, state: &Rc<RefCell<FreecamRuntime>>) -> Result<Flow> {
    let mut fc = state.borrow_mut();
    if !fc.active {
        return Ok(Flow::Stop);
    }
    let Some(cam) = fc.cam else {
        fc.active = false;
        return Ok(Flow::Stop);
    };
    if !cam.exists() {
        fc.cam = None;
        fc.active = false;
        return Ok(Flow::Stop);
    }

    // While the menu is open, keep camera parameters (FOV, roll) synced without hijacking nav keys.
    if viper::host::any_menu_blocking() {
        fc.view.fov = fc.fov_deg.clamp(20.0, 120.0);
        fc.view.rotation.roll = fc.roll_deg.clamp(-90.0, 90.0).to_radians();
        let _ = cam.set_view(fc.view);
        return Ok(Flow::Continue);
    }

    let dt: f32 = 0.016;
    let look_lr = deadzone(controls::value(g, controls::LOOK_LR));
    let look_ud = deadzone(controls::value(g, controls::LOOK_UD));
    let move_lr = deadzone(controls::value(g, controls::MOVE_LR));
    let move_fwd = -deadzone(controls::value(g, controls::MOVE_UD));

    let up_in = if controls::pressed(g, controls::JUMP) { 1.0 } else { 0.0 };
    let down_in = if controls::pressed(g, controls::DUCK) || controls::pressed(g, controls::COVER) {
        1.0
    } else {
        0.0
    };
    let move_up = up_in - down_in;

    let sprint = controls::pressed(g, controls::SPRINT);
    let slow = controls::pressed(g, controls::AIM);

    let look_rate: f32 = 1.65;
    fc.view.rotation.yaw -= look_lr * look_rate * dt;
    fc.view.rotation.pitch =
        (fc.view.rotation.pitch - look_ud * look_rate * dt).clamp(-1.52, 1.52);
    fc.view.rotation.roll = fc.roll_deg.clamp(-90.0, 90.0).to_radians();
    fc.view.fov = fc.fov_deg.clamp(20.0, 120.0);

    let fwd = viper::camera::direction(Rotation {
        pitch: fc.view.rotation.pitch,
        roll: 0.0,
        yaw: fc.view.rotation.yaw,
    });
    let hlen = crate::sqrt_f32(fwd.x * fwd.x + fwd.y * fwd.y);
    let right = if hlen > 0.001 {
        Vec3::new(fwd.y / hlen, -fwd.x / hlen, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };

    let mut wish = Vec3::new(
        fwd.x * move_fwd + right.x * move_lr,
        fwd.y * move_fwd + right.y * move_lr,
        fwd.z * move_fwd + move_up,
    );
    let wlen = crate::sqrt_f32(wish.x * wish.x + wish.y * wish.y + wish.z * wish.z);
    if wlen > 1.0 {
        wish = Vec3::new(wish.x / wlen, wish.y / wlen, wish.z / wlen);
    }

    let mut mult = fc.speed_mult.clamp(0.25, 5.0);
    if sprint {
        mult *= 2.5;
    } else if slow {
        mult *= 0.35;
    }
    let max_speed = 30.0 * mult;
    let target = Vec3::new(wish.x * max_speed, wish.y * max_speed, wish.z * max_speed);
    // Smooth exponential velocity response.
    let alpha: f32 = 0.18;
    fc.velocity = Vec3::new(
        fc.velocity.x + (target.x - fc.velocity.x) * alpha,
        fc.velocity.y + (target.y - fc.velocity.y) * alpha,
        fc.velocity.z + (target.z - fc.velocity.z) * alpha,
    );
    if wlen < 0.01 && fc.velocity.length() < 0.05 {
        fc.velocity = Vec3::ZERO;
    }

    fc.view.position = Vec3::new(
        (fc.view.position.x + fc.velocity.x * dt).clamp(LEONIDA_MIN_X, LEONIDA_MAX_X),
        (fc.view.position.y + fc.velocity.y * dt).clamp(LEONIDA_MIN_Y, LEONIDA_MAX_Y),
        (fc.view.position.z + fc.velocity.z * dt).clamp(-200.0, 4000.0),
    );
    let _ = cam.set_view(fc.view);
    let _ = g.set_streaming_focus(Some(fc.view.position), 2_000);

    // Prevent player ped movement while flying freecam.
    controls::disable(g, controls::MOVE_LR);
    controls::disable(g, controls::MOVE_UD);
    controls::disable(g, controls::JUMP);
    controls::disable(g, Control::named("INPUT_ATTACK"));

    Ok(Flow::Continue)
}

impl WorldExtras {
    pub fn owns_page(page: u32) -> bool {
        (PAGE_POI_CATS..=PAGE_PHOTO_MODE).contains(&page)
    }

    pub fn poi_cats_page(&self) -> Page {
        let mut rows = alloc::vec![Row::submenu("Search All 2,757 Leonida POIs")
            .id("poi_all")
            .detail(format!("{}", WORLD_POIS.len()))
            .description("Search every verified shop, safehouse, gym, landmark, and district in Leonida.")];
        for &(label, count) in POI_CATS.iter() {
            rows.push(
                Row::submenu(label)
                    .detail(format!("{count}"))
                    .description(format!("Browse {count} verified {label} teleport points.")),
            );
        }
        Page::new(PAGE_POI_CATS, "Leonida World POIs (2,757)", rows).key("world_pois")
    }

    fn build_poi_rows(&mut self, query: &str) -> Vec<Row> {
        self.listed_pois.clear();
        let mut rows = Vec::new();
        let mut total = 0usize;
        for (i, p) in WORLD_POIS.iter().enumerate() {
            if let Some(cat) = self.poi_cat_filter {
                if p.cat != cat {
                    continue;
                }
            }
            if !query.is_empty() && !ci_contains(p.name(), query) {
                continue;
            }
            total += 1;
            if rows.len() < MAX_DISPLAY_ROWS {
                self.listed_pois.push(i);
                let cat_label = POI_CATS
                    .get(p.cat as usize)
                    .map(|&(l, _)| l)
                    .unwrap_or("POI");
                rows.push(
                    Row::action(p.name())
                        .detail(format!("{:.0}, {:.0}", p.x, p.y))
                        .description(format!("{cat_label} ({:.1}, {:.1}, {:.1})", p.x, p.y, p.z)),
                );
            }
        }
        if total > MAX_DISPLAY_ROWS {
            rows.push(
                Row::action(format!("... +{} more (type to search)", total - MAX_DISPLAY_ROWS))
                    .id("more_hint"),
            );
        }
        if rows.is_empty() {
            rows.push(Row::action("No matching POIs").id("none"));
        }
        rows
    }

    pub fn ocean_water_page(&self) -> Page {
        let mut rows = alloc::vec![
            Row::int("Ocean Waves (Beaufort Scale)", i64::from(self.beaufort_scale), -1, 12, 1)
                .id("beaufort")
                .detail(if self.beaufort_scale < 0 { "Natural" } else { "Bft" })
                .description("-1 = Natural weather waves, 0 = Mirror Calm, 6 = Strong Breeze, 12 = Hurricane."),
            Row::int("Flood Leonida Water Height", i64::from(self.water_height_m), -10, 100, 1)
                .id("water_height")
                .detail("m")
                .description("Global water surface offset in meters (-10m drained to +100m flood)."),
        ];
        for (idx, &(label, meters)) in FLOOD_PRESETS.iter().enumerate() {
            let id = match idx {
                0 => "flood_0",
                1 => "flood_1",
                2 => "flood_2",
                3 => "flood_3",
                4 => "flood_4",
                _ => "flood_5",
            };
            rows.push(
                Row::action(format!("Preset: {label}"))
                    .id(id)
                    .detail(format!("{meters:+}m"))
                    .description("Applies this global water height offset across Leonida."),
            );
        }
        rows.push(
            Row::action("Reset Ocean & Water to Natural")
                .id("water_reset")
                .description("Restores natural ocean waves (-1) and default sea level (0m)."),
        );
        Page::new(PAGE_OCEAN_WATER, "Ocean Waves & Flood Leonida", rows).key("ocean_water")
    }

    pub fn photo_mode_page(&self) -> Page {
        let fc = self.freecam.borrow();
        let speed_opts: Vec<String> = SPEED_PRESETS.iter().map(|&(l, _)| String::from(l)).collect();
        Page::new(
            PAGE_PHOTO_MODE,
            "6-DoF Photo Mode / Free-Cam",
            alloc::vec![
                Row::toggle("Enable 6-DoF Free-Cam", fc.active)
                    .id("fc_enable")
                    .no_remember()
                    .description("Detach camera (Move: WASD/L-Stick, Look: Mouse/R-Stick, Up/Down: Jump/Duck, Sprint/Aim: Fast/Slow)."),
                Row::list("Camera Speed Preset", speed_opts, fc.speed_idx)
                    .id("fc_speed")
                    .no_remember()
                    .description("Flight speed multiplier preset (Slow 0.35x to Turbo 4.5x)."),
                Row::int("Field of View (FOV)", fc.fov_deg as i64, 20, 120, 2)
                    .id("fc_fov")
                    .detail("deg")
                    .no_remember()
                    .description("Vertical camera FOV in degrees (20 tele to 120 ultra-wide)."),
                Row::int("Camera Roll (Dutch Tilt)", fc.roll_deg as i64, -90, 90, 5)
                    .id("fc_roll")
                    .detail("deg")
                    .no_remember()
                    .description("Roll tilt angle in degrees (-90 to +90)."),
                Row::action("Reset Roll to 0 deg")
                    .id("fc_reset_roll")
                    .description("Levels the camera horizon back to 0 degrees."),
                Row::toggle("Freeze World", fc.freeze_world)
                    .id("fc_freeze")
                    .no_remember()
                    .description("Freezes world time & player ped for crisp mid-action photography."),
                Row::toggle("Hide HUD", fc.hide_hud)
                    .id("fc_hide_hud")
                    .no_remember()
                    .description("Hides the game HUD via SET_HUD_ENABLED for clean screenshots."),
                Row::action("Teleport Player to Camera")
                    .id("fc_tp_player")
                    .description("Moves the player to the Free-Cam's current world position."),
            ],
        )
        .key("photo_mode")
    }

    fn set_freecam_active(&mut self, g: &Game<'_>, on: bool) -> Result<()> {
        if on {
            if self.freecam.borrow().active {
                return Ok(());
            }
            let view = g.gameplay_camera();
            let cam = g.create_camera(view.position, view.rotation, view.fov)?;
            g.render_cameras(&cam, 250)?;
            {
                let mut fc = self.freecam.borrow_mut();
                fc.active = true;
                fc.cam = Some(cam);
                fc.view = view;
                fc.fov_deg = view.fov.clamp(20.0, 120.0);
                fc.roll_deg = 0.0;
                fc.velocity = Vec3::ZERO;
            }
            set_player_frozen(g, true);
            let st = Rc::clone(&self.freecam);
            self.freecam_task = Some(g.every(16, move |g| freecam_tick(g, &st)));
            let _ = g.notify("6-DoF Free-Cam ON (close menu to fly)");
        } else {
            if let Some(id) = self.freecam_task.take() {
                g.cancel(id);
            }
            let (old_cam, was_frozen, was_hud) = {
                let mut fc = self.freecam.borrow_mut();
                fc.active = false;
                let c = fc.cam.take();
                let fw = fc.freeze_world;
                let hh = fc.hide_hud;
                fc.freeze_world = false;
                fc.hide_hud = false;
                (c, fw, hh)
            };
            let _ = g.stop_rendering_cameras(250);
            let _ = g.set_streaming_focus(None, 0);
            if let Some(c) = old_cam {
                g.after(300, move |_| {
                    c.destroy();
                    Ok(())
                });
            }
            set_player_frozen(g, false);
            if was_frozen {
                let _ = g.set_slow_motion(None);
                g.freeze_clock(false);
            }
            if was_hud {
                apply_hud_hidden(g, false);
            }
            let _ = g.notify("6-DoF Free-Cam OFF");
        }
        Ok(())
    }

    pub fn stand_down(&mut self, g: &Game<'_>) {
        if self.freecam.borrow().active {
            let _ = self.set_freecam_active(g, false);
        }
        if self.freecam.borrow().hide_hud {
            self.freecam.borrow_mut().hide_hud = false;
            apply_hud_hidden(g, false);
        }
        if self.freecam.borrow().freeze_world {
            self.freecam.borrow_mut().freeze_world = false;
            let _ = g.set_slow_motion(None);
            set_player_frozen(g, false);
        }
        if self.beaufort_scale >= 0 {
            self.beaufort_scale = -1;
            apply_beaufort(g, -1);
        }
        if self.water_height_m != 0 {
            self.water_height_m = 0;
            apply_water_height(g, 0);
        }
    }

    pub fn selected(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, id: &str) -> Result<()> {
        match (page, id) {
            (PAGE_POI_CATS, "poi_all") => {
                self.poi_cat_filter = None;
                let rows = self.build_poi_rows("");
                menu.push(
                    Page::new(PAGE_POI_LIST, "All Leonida POIs (2,757)", rows)
                        .with_search()
                        .key("poi_all_list"),
                );
            }
            (PAGE_OCEAN_WATER, "water_reset") => {
                self.beaufort_scale = -1;
                self.water_height_m = 0;
                apply_beaufort(g, -1);
                apply_water_height(g, 0);
                if let Some(p) = menu.page_mut() {
                    let fresh = self.ocean_water_page();
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Ocean waves & water height restored to natural");
            }
            (PAGE_OCEAN_WATER, id) if id.starts_with("flood_") => {
                let idx = id[6..].parse::<usize>().unwrap_or(0);
                if let Some(&(label, meters)) = FLOOD_PRESETS.get(idx) {
                    self.water_height_m = meters;
                    apply_water_height(g, meters);
                    if let Some(p) = menu.page_mut() {
                        let fresh = self.ocean_water_page();
                        p.set_rows(fresh.rows);
                    }
                    let _ = g.notify(&format!("Water height: {label}"));
                }
            }
            (PAGE_PHOTO_MODE, "fc_reset_roll") => {
                {
                    let mut fc = self.freecam.borrow_mut();
                    fc.roll_deg = 0.0;
                    fc.view.rotation.roll = 0.0;
                    if let Some(cam) = fc.cam {
                        let _ = cam.set_view(fc.view);
                    }
                }
                if let Some(p) = menu.page_mut() {
                    let fresh = self.photo_mode_page();
                    p.set_rows(fresh.rows);
                }
                let _ = g.notify("Camera roll reset to 0 deg");
            }
            (PAGE_PHOTO_MODE, "fc_tp_player") => {
                let pos = {
                    let fc = self.freecam.borrow();
                    if fc.active {
                        fc.view.position
                    } else {
                        g.gameplay_camera().position
                    }
                };
                if let Ok(me) = g.player() {
                    let _ = me.teleport(pos);
                    let _ = g.notify(&format!(
                        "Teleported player to camera ({:.1}, {:.1}, {:.1})",
                        pos.x, pos.y, pos.z
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn picked(&mut self, g: &Game<'_>, menu: &mut Menu, page: u32, row: usize) -> Result<()> {
        match page {
            PAGE_POI_CATS => {
                if let Some(cat_idx) = row.checked_sub(1) {
                    if let Some(&(label, _)) = POI_CATS.get(cat_idx) {
                        self.poi_cat_filter = Some(cat_idx as u8);
                        let rows = self.build_poi_rows("");
                        menu.push(
                            Page::new(PAGE_POI_LIST, label, rows)
                                .with_search()
                                .key("poi_cat_list"),
                        );
                    }
                }
            }
            PAGE_POI_LIST => {
                if let Some(&idx) = self.listed_pois.get(row) {
                    let p = &WORLD_POIS[idx];
                    let target = Vec3::new(
                        p.x.clamp(LEONIDA_MIN_X, LEONIDA_MAX_X),
                        p.y.clamp(LEONIDA_MIN_Y, LEONIDA_MAX_Y),
                        p.z + 1.0,
                    );
                    crate::teleport_to(g, target, p.name())?;
                    menu.close();
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub fn search(&mut self, menu: &mut Menu, page: u32, text: &str) -> Result<()> {
        if page == PAGE_POI_LIST {
            let rows = self.build_poi_rows(text);
            if let Some(p) = menu.page_mut() {
                p.set_rows(rows);
            }
        }
        Ok(())
    }

    pub fn toggled(&mut self, g: &Game<'_>, page: u32, id: &str, on: bool) -> Result<()> {
        if page != PAGE_PHOTO_MODE {
            return Ok(());
        }
        match id {
            "fc_enable" => self.set_freecam_active(g, on)?,
            "fc_freeze" => {
                self.freecam.borrow_mut().freeze_world = on;
                if on {
                    let _ = g.set_slow_motion(Some(0.01));
                    g.freeze_clock(true);
                    set_player_frozen(g, true);
                    let _ = g.notify("World frozen for Photo Mode");
                } else {
                    let _ = g.set_slow_motion(None);
                    g.freeze_clock(false);
                    if !self.freecam.borrow().active {
                        set_player_frozen(g, false);
                    }
                    let _ = g.notify("World unfrozen");
                }
            }
            "fc_hide_hud" => {
                self.freecam.borrow_mut().hide_hud = on;
                apply_hud_hidden(g, on);
                let _ = g.notify(&format!("Hide HUD: {}", if on { "ON" } else { "OFF" }));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn changed(&mut self, g: &Game<'_>, page: u32, id: &str, value: RowValue) -> Result<()> {
        match (page, id, value) {
            (PAGE_OCEAN_WATER, "beaufort", RowValue::Int(v)) => {
                let s = (v as i32).clamp(-1, 12);
                self.beaufort_scale = s;
                apply_beaufort(g, s);
                if s < 0 {
                    let _ = g.notify("Ocean waves: Natural");
                } else {
                    let _ = g.notify(&format!("Ocean waves: Beaufort {s}"));
                }
            }
            (PAGE_OCEAN_WATER, "water_height", RowValue::Int(v)) => {
                let m = (v as i32).clamp(-10, 100);
                self.water_height_m = m;
                apply_water_height(g, m);
                let _ = g.notify(&format!("Flood Leonida water height: {m:+}m"));
            }
            (PAGE_PHOTO_MODE, "fc_speed", RowValue::List(i)) => {
                if let Some(&(label, mult)) = SPEED_PRESETS.get(i) {
                    let mut fc = self.freecam.borrow_mut();
                    fc.speed_idx = i;
                    fc.speed_mult = mult;
                    let _ = g.notify(&format!("Free-Cam speed: {label}"));
                }
            }
            (PAGE_PHOTO_MODE, "fc_fov", RowValue::Int(v)) => {
                let fov = (v as f32).clamp(20.0, 120.0);
                let mut fc = self.freecam.borrow_mut();
                fc.fov_deg = fov;
                fc.view.fov = fov;
                if let Some(cam) = fc.cam {
                    let _ = cam.set_fov(fov);
                }
            }
            (PAGE_PHOTO_MODE, "fc_roll", RowValue::Int(v)) => {
                let roll = (v as f32).clamp(-90.0, 90.0);
                let mut fc = self.freecam.borrow_mut();
                fc.roll_deg = roll;
                fc.view.rotation.roll = roll.to_radians();
                if let Some(cam) = fc.cam {
                    let _ = cam.set_view(fc.view);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
