//! Weather Fix (`viper_weather_fix` v0.1.1) — Native Dynamic Weather Fix for GTA VI (`1.0.2.1`).
//!
//! Addresses the GTA VI `1.0.2.1` bug where freeroam weather gets stuck in the initial
//! winter/sunny cycle (staying on sunny days indefinitely with no rain, storms, or fog).
//!
//! ## How It Works (100% Native VIper APIs)
//! - **Mission & Story Cutscene Respect** (`Respect Missions & Cutscenes: On` by default):
//!   Detects active story missions (`MOD_CONTROLLER` `0xB63F_E7D7`) and active cutscenes
//!   (`Game::cutscene_active`). While either is active, pauses completely so GTA VI's story
//!   scripts own weather 100%. When freeroam resumes, waits a 5-second grace period, clears
//!   any stuck sunny persist override, and gently resumes dynamic weather cycling.
//! - **Realistic Leonida / Vice City Markov Weather Engine**:
//!   Transitions smoothly step-by-step, driving the blend itself (`SET_CURR_WEATHER_STATE`) and
//!   holding each finished weather (`Game::set_weather`) until the next transition, so the
//!   game's stuck-sunny cycle can't take it back. Fair weather builds through clouds and overcast before
//!   showers, tropical rain, thunderstorms, or rare tropical storms — never jumping abruptly
//!   from sunny skies straight to a storm, and with an anti-stuck-sunny safeguard so weather
//!   never locks on sunny days. Rare coastal mist and fog form naturally at dawn/night.
//! - **Standardized Mod Menu** (`Weather Fix v0.1.1` via `m.mod_menu(...)`):
//!   Live weather readout, next transition countdown, mission/cutscene pause status, cycle
//!   speed (`Realistic 15-30m` / `Normal 8-15m` / `Fast / Demo 2-4m`), climate presets
//!   (`Leonida Balanced` / `Tropical Storm Season` / `Clear Coast`), plus one-click
//!   `Trigger Next Natural Transition Now` and `Clear Stuck Weather Override` actions.
//!   All settings persist automatically via `Game::store()`.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod model;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use core::cell::RefCell;

use model::{
    weather_hash_name, PauseReason, TickAction, WeatherEngine, WeatherKind, WeatherSettings,
    BLEND_STEP_MS,
};
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Flow, Game, Key, Mod, Result, TaskId};

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.1.1";

/// Verified GTA VI 1.0.2.1 mission-flow controller script module hash (see `crates/viper-rt/src/script.rs`).
/// Loaded while a story mission is active, unloaded in freeroam.
const MOD_CONTROLLER_HASH: u32 = 0xB63F_E7D7;

/// Periodic weather monitor tick interval (ms).
const TICK_PERIOD_MS: u64 = 1_000;

// Menu page & row indices.
const PAGE_MAIN: u32 = 0;
const ROW_ENABLED: usize = 0;
const ROW_RESPECT_MISSIONS: usize = 1;
const ROW_CYCLE_SPEED: usize = 2;
const ROW_CLIMATE_PRESET: usize = 3;
const ROW_NOTIFICATIONS: usize = 4;
const ROW_TRIGGER_NOW: usize = 5;
const ROW_CLEAR_OVERRIDE: usize = 6;
// Read-only live status rows (indices 7..=9).

/// The blend the mod is driving: `SET_CURR_WEATHER_STATE(from, to, t)` moved along every
/// [`BLEND_STEP_MS`] on the game's clock, then the target held with `Game::set_weather`.
#[derive(Clone, Copy)]
struct Anim {
    from: u32,
    to: u32,
    start_ms: u64,
    dur_ms: u64,
}

struct SharedState {
    engine: WeatherEngine,
    tick_task: Option<TaskId>,
    blend_task: Option<TaskId>,
    anim: Option<Anim>,
    now_ms: u64,
}

impl SharedState {
    fn new() -> Self {
        Self {
            engine: WeatherEngine::new(WeatherSettings::default(), 0x5649_5045_5257_5831, 0),
            tick_task: None,
            blend_task: None,
            anim: None,
            now_ms: 0,
        }
    }

    fn load_from_store(&mut self, g: &Game<'_>) {
        let store = g.store();
        self.engine.settings = WeatherSettings::from_lookup(|k| store.get(k));
        if !self.engine.settings.enabled {
            self.engine.pause_reason = PauseReason::Disabled;
        }
    }

    fn save_to_store(&self, g: &Game<'_>) {
        let store = g.store();
        for (k, v) in self.engine.settings.to_store_pairs() {
            let _ = store.set(k, v);
        }
    }

    fn seed_from_world(&mut self, g: &Game<'_>) {
        let (h, m, s) = g.clock_time();
        let d = g.date();
        let ws = g.weather_state();
        let seed = ((d.year as u64) << 40)
            ^ ((d.month as u64) << 32)
            ^ ((d.day as u64) << 24)
            ^ ((h as u64) << 16)
            ^ ((m as u64) << 8)
            ^ (s as u64)
            ^ ((ws.from as u64) << 32)
            ^ (ws.to as u64)
            ^ 0xA5A5_5A5A_1234_5678;
        self.engine.rng = model::Rng::new(seed);
        if let Some(k) = WeatherKind::from_hash(ws.to).or_else(|| WeatherKind::from_hash(ws.from)) {
            self.engine.current_known = k;
        }
        self.engine.reschedule(self.now_ms);
    }

    fn run_tick(&mut self, g: &Game<'_>) {
        self.now_ms = self.now_ms.saturating_add(TICK_PERIOD_MS);
        let in_mission = g.script(MOD_CONTROLLER_HASH).is_some();
        let in_cutscene = g.cutscene_active();
        let ws = g.weather_state();
        let (hour, _, _) = g.clock_time();

        let action = self
            .engine
            .tick(self.now_ms, in_mission, in_cutscene, ws.from, ws.to, hour);

        match action {
            TickAction::NoOp => {}
            TickAction::ClearStuckOnResume => {
                g.clear_weather();
                let _ = g.set_rain_level(None);
                let _ = g.set_snow_level(None);
                viper::log!(
                    "weather-fix: freeroam resumed after story/cutscene with stuck sunny weather — cleared persist"
                );
            }
            TickAction::Hold { target } => {
                self.anim = None;
                match g.set_weather(target.hash()) {
                    Ok(()) => viper::log!(
                        "weather-fix: blend to {} finished (state {:#010x}/{:#010x}); holding it",
                        target.name(),
                        ws.from,
                        ws.to
                    ),
                    Err(e) => viper::log!("weather-fix: holding {} failed: {e}", target.name()),
                }
            }
            TickAction::BlendTo {
                from,
                target,
                blend_seconds,
            } => {
                match self.start_blend(g, from, target, blend_seconds) {
                    Ok(()) => {
                        viper::log!(
                            "weather-fix: blending to {} ({:#010x}) over {:.0}s (preset={}, speed={})",
                            target.name(),
                            target.hash(),
                            blend_seconds,
                            self.engine.settings.climate_preset.as_str(),
                            self.engine.settings.cycle_speed.as_str(),
                        );
                        if self.engine.settings.notifications {
                            let _ = g.notify(&format!("Weather shifting to {}", target.name()));
                        }
                    }
                    Err(e) => {
                        viper::log!(
                            "weather-fix: blend_weather({}) failed: {e}",
                            target.name()
                        );
                    }
                }
            }
        }
    }

    /// Starts the mod-driven blend. Never clears the held weather first (that hands the weather
    /// to the game's stuck cycle: an instant jump to Sunny).
    fn start_blend(&mut self, g: &Game<'_>, from: u32, target: WeatherKind, seconds: f32) -> Result<()> {
        // Nothing held yet: start from what the game's own cycle mostly shows (it may be mid-blend).
        let from = if self.engine.held.is_none() {
            let ws = g.weather_state();
            if ws.blend < 0.5 { ws.from } else { ws.to }
        } else {
            from
        };
        g.set_weather_state(from, target.hash(), 0.0)?;
        self.anim = Some(Anim {
            from,
            to: target.hash(),
            start_ms: g.now_ms(),
            dur_ms: ((seconds * 1000.0) as u64).max(1),
        });
        Ok(())
    }

    /// One blend step (every [`BLEND_STEP_MS`]).
    fn step_blend(&mut self, g: &Game<'_>) {
        let Some(a) = self.anim else { return };
        if self.engine.pending.is_none() {
            // Paused (story, disabled) or released: the blend is no longer ours to drive.
            self.anim = None;
            return;
        }
        let t = g.now_ms().saturating_sub(a.start_ms) as f32 / a.dur_ms as f32;
        if t >= 1.0 {
            // Hold it now; the engine's Hold on its next tick confirms (same weather, no change).
            let _ = g.set_weather(a.to);
            self.anim = None;
        } else {
            let _ = g.set_weather_state(a.from, a.to, t);
        }
    }

    fn trigger_next_now(&mut self, g: &Game<'_>) -> Result<WeatherKind> {
        let ws = g.weather_state();
        let (hour, _, _) = g.clock_time();
        let (target, blend_secs) = self.engine.trigger_now(self.now_ms, ws.to, hour);
        let from = self.engine.pending.map_or(ws.to, |p| p.from);
        self.start_blend(g, from, target, blend_secs)?;
        viper::log!(
            "weather-fix: manual natural transition -> {} ({:#010x}) over {:.0}s",
            target.name(),
            target.hash(),
            blend_secs
        );
        let _ = g.notify(&format!(
            "Weather Fix: blending to {} ({:.0}s)",
            target.name(),
            blend_secs
        ));
        Ok(target)
    }

    fn clear_stuck_override(&mut self, g: &Game<'_>) {
        g.clear_weather();
        let _ = g.set_rain_level(None);
        let _ = g.set_snow_level(None);
        self.engine.release();
        self.anim = None;
        self.engine.reschedule(self.now_ms);
        viper::log!("weather-fix: cleared weather persist & rain/snow overrides");
        let _ = g.notify("Weather Fix: cleared stuck weather override");
    }
}

// ---------------------------------------------------------------------------
// Standardized In-Game Mod Menu (`Weather Fix v0.1.1`)
// ---------------------------------------------------------------------------

struct WeatherFixMenu {
    shared: Rc<RefCell<SharedState>>,
}

impl WeatherFixMenu {
    fn build_page(&self, g: &Game<'_>) -> Page {
        let st = self.shared.borrow();
        let s = st.engine.settings;
        let ws = g.weather_state();

        let current_weather_detail = if ws.from == ws.to || ws.blend <= 0.01 {
            String::from(weather_hash_name(ws.from))
        } else if ws.blend >= 0.99 {
            String::from(weather_hash_name(ws.to))
        } else {
            format!(
                "{} -> {} ({:.0}%)",
                weather_hash_name(ws.from),
                weather_hash_name(ws.to),
                ws.blend * 100.0
            )
        };

        let countdown = st.engine.countdown_label(st.now_ms);
        let status_label = st.engine.pause_reason.label();
        let transitions = st.engine.transitions_applied;

        let rows = vec![
            Row::toggle("Dynamic Weather Fix", s.enabled).description(
                "Breaks the GTA VI 1.0.2.1 stuck-sunny bug with smooth natural Leonida weather cycling.",
            ),
            Row::toggle("Respect Missions & Cutscenes", s.respect_missions).description(
                "Pause automatically during story missions and cutscenes so Rockstar scripts own weather.",
            ),
            Row::action("Cycle Speed")
                .detail(s.cycle_speed.label())
                .description(
                    "How often natural weather shifts occur. Use Fast / Demo (2-4 min) for quick testing.",
                ),
            Row::action("Climate Preset")
                .detail(s.climate_preset.label())
                .description(
                    "Leonida Balanced (subtropical mix), Tropical Storm Season, or Clear Coast.",
                ),
            Row::toggle("Shift Notifications", s.notifications)
                .description("Show a brief HUD notification whenever a scheduled weather shift begins."),
            Row::action("Trigger Next Natural Transition Now").description(
                "Immediately clear any stuck override and smoothly blend to the next natural weather.",
            ),
            Row::action("Clear Stuck Weather Override").description(
                "Release any stuck persistent weather, rain, or snow override back to the game.",
            ),
            Row::action("Current Weather")
                .detail(current_weather_detail)
                .description("Live weather state reported by GTA VI (GET_CURR_WEATHER_STATE)."),
            Row::action("Next Scheduled Transition")
                .detail(countdown)
                .description(format!(
                    "Time remaining until next natural shift ({transitions} applied this session)."
                )),
            Row::action("Status")
                .detail(status_label)
                .description("Active in freeroam; automatically pauses during story missions & cutscenes."),
        ];

        Page::new(PAGE_MAIN, format!("Weather Fix v{MOD_VERSION}"), rows)
    }

    fn refresh(&self, g: &Game<'_>, menu: &mut Menu) {
        let page = self.build_page(g);
        if let Some(cur) = menu.page_mut() {
            cur.set_rows(page.rows);
        }
    }
}

impl MenuHandler for WeatherFixMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.build_page(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        if let Event::Selected { page: PAGE_MAIN, row } = event {
            {
                let mut st = self.shared.borrow_mut();
                let now = st.now_ms;
                match row {
                    ROW_ENABLED => {
                        st.engine.settings.enabled = !st.engine.settings.enabled;
                        if st.engine.settings.enabled {
                            st.engine.pause_reason = PauseReason::Active;
                            st.engine.reschedule(now);
                        } else {
                            st.engine.pause_reason = PauseReason::Disabled;
                            // Hand the weather back to the game.
                            st.engine.release();
                            st.anim = None;
                            g.clear_weather();
                        }
                        st.save_to_store(g);
                    }
                    ROW_RESPECT_MISSIONS => {
                        st.engine.settings.respect_missions = !st.engine.settings.respect_missions;
                        st.save_to_store(g);
                    }
                    ROW_CYCLE_SPEED => {
                        st.engine.settings.cycle_speed = st.engine.settings.cycle_speed.next();
                        st.engine.reschedule(now);
                        st.save_to_store(g);
                    }
                    ROW_CLIMATE_PRESET => {
                        st.engine.settings.climate_preset = st.engine.settings.climate_preset.next();
                        st.save_to_store(g);
                    }
                    ROW_NOTIFICATIONS => {
                        st.engine.settings.notifications = !st.engine.settings.notifications;
                        st.save_to_store(g);
                    }
                    ROW_TRIGGER_NOW => {
                        let _ = st.trigger_next_now(g);
                    }
                    ROW_CLEAR_OVERRIDE => {
                        st.clear_stuck_override(g);
                    }
                    _ => {}
                }
            }
            self.refresh(g, menu);
        }
        Ok(())
    }

    fn tick(&mut self, g: &Game<'_>, menu: &mut Menu) {
        self.refresh(g, menu);
    }
}

// ---------------------------------------------------------------------------
// Mod Registration
// ---------------------------------------------------------------------------

fn register(m: &mut Mod) {
    m.author("VIper Community");
    m.description(
        "Native dynamic weather fix for GTA VI 1.0.2.1: breaks the stuck-sunny bug with smooth Leonida weather cycling while respecting missions and cutscenes.",
    );

    let shared = Rc::new(RefCell::new(SharedState::new()));

    // Standardized Mod Menu (no hardcoded F# key; VIper Launcher assigns a free F5-F12 key).
    m.mod_menu(WeatherFixMenu {
        shared: Rc::clone(&shared),
    });

    // Optional unbound actions players can bind in Key Bindings if desired.
    {
        let s = Rc::clone(&shared);
        m.action("trigger_next_weather", Key::None, move |g| {
            let _ = s.borrow_mut().trigger_next_now(g)?;
            Ok(())
        });
    }
    {
        let s = Rc::clone(&shared);
        m.action("clear_stuck_weather", Key::None, move |g| {
            s.borrow_mut().clear_stuck_override(g);
            Ok(())
        });
    }

    // Start the periodic 1-second weather engine monitor once the player enters the world.
    {
        let s = Rc::clone(&shared);
        m.on_start(move |g| {
            {
                let mut st = s.borrow_mut();
                st.load_from_store(g);
                st.seed_from_world(g);
                if let Some(old) = st.tick_task.take() {
                    g.cancel(old);
                }
            }

            let s_tick = Rc::clone(&s);
            let task = g.every(TICK_PERIOD_MS, move |g| {
                s_tick.borrow_mut().run_tick(g);
                Ok(Flow::Continue)
            });
            let s_blend = Rc::clone(&s);
            let blend_task = g.every(BLEND_STEP_MS, move |g| {
                s_blend.borrow_mut().step_blend(g);
                Ok(Flow::Continue)
            });

            {
                let mut st = s.borrow_mut();
                st.tick_task = Some(task);
                if let Some(old) = st.blend_task.replace(blend_task) {
                    g.cancel(old);
                }
                viper::log!(
                    "weather-fix v{MOD_VERSION}: ready (enabled={}, respect_missions={}, speed={}, preset={})",
                    st.engine.settings.enabled,
                    st.engine.settings.respect_missions,
                    st.engine.settings.cycle_speed.as_str(),
                    st.engine.settings.climate_preset.as_str(),
                );
            }
            Ok(())
        });
    }

    // Clean teardown on hot reload or unload.
    {
        let s = Rc::clone(&shared);
        m.on_unload(move |g| {
            let mut st = s.borrow_mut();
            if let Some(task) = st.tick_task.take() {
                g.cancel(task);
            }
            if let Some(task) = st.blend_task.take() {
                g.cancel(task);
            }
            if !st.engine.pause_reason.is_paused() {
                g.clear_weather();
            }
            viper::log!("weather-fix v{MOD_VERSION}: unloaded cleanly");
            Ok(())
        });
    }
}
