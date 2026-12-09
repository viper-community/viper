//! Pure `no_std` Leonida / Vice City dynamic weather model, Markov transition engine,
//! mission/cutscene pause state machine, and settings serialization.
//!
//! Kept completely free of live-game FFI so every invariant can be verified on the host
//! with `cargo test --lib`.

use alloc::format;
use alloc::string::String;
use viper::weather;

/// Post-mission / post-cutscene grace period before resuming dynamic weather (ms).
pub const POST_PAUSE_GRACE_MS: u64 = 5_000;

/// How often the mod moves its own blend along (`SET_CURR_WEATHER_STATE`), in ms.
pub const BLEND_STEP_MS: u64 = 50;

/// Maximum consecutive Sunny/Clear picks before forcing a cloud buildup transition so
/// freeroam can never get stuck in an indefinite sunny loop.
pub const MAX_CONSECUTIVE_SUNNY: u8 = 2;

/// Store keys for `g.store()` persistence.
pub const KEY_ENABLED: &str = "weather_fix.enabled";
pub const KEY_RESPECT_MISSIONS: &str = "weather_fix.respect_missions";
pub const KEY_CYCLE_SPEED: &str = "weather_fix.cycle_speed";
pub const KEY_CLIMATE_PRESET: &str = "weather_fix.climate_preset";
pub const KEY_NOTIFICATIONS: &str = "weather_fix.notifications";

/// Verified GTA VI weather types used by the Leonida dynamic weather Markov graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeatherKind {
    Sunny,
    Clear,
    Misty,
    Fog,
    Clouds,
    Overcast,
    DarkOvercast,
    Drizzle,
    Shower,
    Rain,
    Thunder,
    Thunderstorm,
    Hurricane,
}

impl WeatherKind {
    pub const ALL: [WeatherKind; 13] = [
        WeatherKind::Sunny,
        WeatherKind::Clear,
        WeatherKind::Misty,
        WeatherKind::Fog,
        WeatherKind::Clouds,
        WeatherKind::Overcast,
        WeatherKind::DarkOvercast,
        WeatherKind::Drizzle,
        WeatherKind::Shower,
        WeatherKind::Rain,
        WeatherKind::Thunder,
        WeatherKind::Thunderstorm,
        WeatherKind::Hurricane,
    ];

    pub const fn hash(self) -> u32 {
        match self {
            WeatherKind::Sunny => weather::SUNNY,
            WeatherKind::Clear => weather::CLEAR,
            WeatherKind::Misty => weather::MISTY,
            WeatherKind::Fog => weather::FOG,
            WeatherKind::Clouds => weather::CLOUDS,
            WeatherKind::Overcast => weather::OVERCAST,
            WeatherKind::DarkOvercast => weather::DARK_OVERCAST,
            WeatherKind::Drizzle => weather::DRIZZLE,
            WeatherKind::Shower => weather::SHOWER,
            WeatherKind::Rain => weather::RAIN,
            WeatherKind::Thunder => weather::THUNDER,
            WeatherKind::Thunderstorm => weather::THUNDERSTORM,
            WeatherKind::Hurricane => weather::HURRICANE,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            WeatherKind::Sunny => "Sunny",
            WeatherKind::Clear => "Clear",
            WeatherKind::Misty => "Misty",
            WeatherKind::Fog => "Fog",
            WeatherKind::Clouds => "Partly Cloudy",
            WeatherKind::Overcast => "Overcast",
            WeatherKind::DarkOvercast => "Humid / Dark Overcast",
            WeatherKind::Drizzle => "Light Drizzle",
            WeatherKind::Shower => "Tropical Shower",
            WeatherKind::Rain => "Tropical Rain",
            WeatherKind::Thunder => "Thunder",
            WeatherKind::Thunderstorm => "Thunderstorm",
            WeatherKind::Hurricane => "Tropical Storm",
        }
    }

    pub const fn from_hash(h: u32) -> Option<Self> {
        match h {
            weather::SUNNY => Some(WeatherKind::Sunny),
            weather::CLEAR => Some(WeatherKind::Clear),
            weather::MISTY => Some(WeatherKind::Misty),
            weather::FOG => Some(WeatherKind::Fog),
            weather::CLOUDS => Some(WeatherKind::Clouds),
            weather::OVERCAST => Some(WeatherKind::Overcast),
            weather::DARK_OVERCAST => Some(WeatherKind::DarkOvercast),
            weather::DRIZZLE => Some(WeatherKind::Drizzle),
            weather::SHOWER => Some(WeatherKind::Shower),
            weather::RAIN => Some(WeatherKind::Rain),
            weather::THUNDER => Some(WeatherKind::Thunder),
            weather::THUNDERSTORM => Some(WeatherKind::Thunderstorm),
            weather::HURRICANE => Some(WeatherKind::Hurricane),
            _ => None,
        }
    }

    /// Whether this weather counts as fair/sunny (used for stuck-sunny detection).
    pub const fn is_sunny_or_clear(self) -> bool {
        matches!(self, WeatherKind::Sunny | WeatherKind::Clear)
    }

    /// Whether this weather is precipitation or storm.
    pub const fn is_storm_or_rain(self) -> bool {
        matches!(
            self,
            WeatherKind::Drizzle
                | WeatherKind::Shower
                | WeatherKind::Rain
                | WeatherKind::Thunder
                | WeatherKind::Thunderstorm
                | WeatherKind::Hurricane
        )
    }
}

/// Human-readable label for any GTA VI weather hash (including Hail / Sandstorm / unknown).
pub fn weather_hash_name(hash: u32) -> &'static str {
    if let Some(k) = WeatherKind::from_hash(hash) {
        return k.name();
    }
    match hash {
        weather::HAIL => "Hail",
        weather::SANDSTORM => "Sandstorm",
        _ => "Unknown",
    }
}

/// How frequently the dynamic weather engine schedules natural transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleSpeed {
    /// 15–30 real minutes per weather hold; 75 s smooth blend.
    Realistic,
    /// 8–15 real minutes per weather hold; 50 s smooth blend.
    Normal,
    /// 2–4 real minutes per weather hold; 20 s smooth blend (ideal for quick testing).
    FastDemo,
}

impl CycleSpeed {
    pub const fn as_str(self) -> &'static str {
        match self {
            CycleSpeed::Realistic => "realistic",
            CycleSpeed::Normal => "normal",
            CycleSpeed::FastDemo => "fast_demo",
        }
    }

    pub fn parse(s: &str) -> Self {
        let t = s.trim();
        if t.eq_ignore_ascii_case("realistic") || t == "0" {
            CycleSpeed::Realistic
        } else if t.eq_ignore_ascii_case("fast_demo")
            || t.eq_ignore_ascii_case("fast")
            || t == "2"
        {
            CycleSpeed::FastDemo
        } else {
            CycleSpeed::Normal
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            CycleSpeed::Realistic => "Realistic (15-30 min)",
            CycleSpeed::Normal => "Normal (8-15 min)",
            CycleSpeed::FastDemo => "Fast / Demo (2-4 min)",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            CycleSpeed::Realistic => CycleSpeed::Normal,
            CycleSpeed::Normal => CycleSpeed::FastDemo,
            CycleSpeed::FastDemo => CycleSpeed::Realistic,
        }
    }

    /// `(min_ms, max_ms)` interval between natural transitions.
    pub const fn interval_bounds_ms(self) -> (u64, u64) {
        match self {
            CycleSpeed::Realistic => (15 * 60 * 1000, 30 * 60 * 1000),
            CycleSpeed::Normal => (8 * 60 * 1000, 15 * 60 * 1000),
            CycleSpeed::FastDemo => (2 * 60 * 1000, 4 * 60 * 1000),
        }
    }

    /// Smooth native blend duration passed to `Game::blend_weather(hash, seconds)`.
    pub const fn blend_seconds(self) -> f32 {
        match self {
            CycleSpeed::Realistic => 75.0,
            CycleSpeed::Normal => 50.0,
            CycleSpeed::FastDemo => 20.0,
        }
    }

    /// Sample a randomized hold duration within `[min_ms, max_ms]`.
    pub fn sample_interval_ms(self, rng: &mut Rng) -> u64 {
        let (min_ms, max_ms) = self.interval_bounds_ms();
        let span = max_ms - min_ms;
        if span == 0 {
            return min_ms;
        }
        min_ms + (rng.next_u64() % (span + 1))
    }
}

/// Climate weighting presets tuned for Leonida / Vice City.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClimatePreset {
    /// Subtropical Florida mix: sunny stretches, afternoon clouds, tropical showers, occasional storms.
    LeonidaBalanced,
    /// Heavier humidity, frequent rain/thunderstorms, occasional tropical storms.
    TropicalStormSeason,
    /// Brighter coastal weather with lighter clouds/showers and rarer thunderstorms.
    ClearCoast,
}

impl ClimatePreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            ClimatePreset::LeonidaBalanced => "leonida_balanced",
            ClimatePreset::TropicalStormSeason => "tropical_storm_season",
            ClimatePreset::ClearCoast => "clear_coast",
        }
    }

    pub fn parse(s: &str) -> Self {
        let t = s.trim();
        if t.eq_ignore_ascii_case("tropical_storm_season")
            || t.eq_ignore_ascii_case("tropical")
            || t == "1"
        {
            ClimatePreset::TropicalStormSeason
        } else if t.eq_ignore_ascii_case("clear_coast")
            || t.eq_ignore_ascii_case("clear")
            || t == "2"
        {
            ClimatePreset::ClearCoast
        } else {
            ClimatePreset::LeonidaBalanced
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            ClimatePreset::LeonidaBalanced => "Leonida Balanced",
            ClimatePreset::TropicalStormSeason => "Tropical Storm Season",
            ClimatePreset::ClearCoast => "Clear Coast",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            ClimatePreset::LeonidaBalanced => ClimatePreset::TropicalStormSeason,
            ClimatePreset::TropicalStormSeason => ClimatePreset::ClearCoast,
            ClimatePreset::ClearCoast => ClimatePreset::LeonidaBalanced,
        }
    }
}

/// Persisted mod settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeatherSettings {
    pub enabled: bool,
    pub respect_missions: bool,
    pub cycle_speed: CycleSpeed,
    pub climate_preset: ClimatePreset,
    pub notifications: bool,
}

impl Default for WeatherSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            respect_missions: true,
            cycle_speed: CycleSpeed::Normal,
            climate_preset: ClimatePreset::LeonidaBalanced,
            notifications: false,
        }
    }
}

impl WeatherSettings {
    /// Export settings as `(key, value)` pairs for `g.store()`.
    pub fn to_store_pairs(self) -> [(&'static str, &'static str); 5] {
        [
            (KEY_ENABLED, if self.enabled { "true" } else { "false" }),
            (
                KEY_RESPECT_MISSIONS,
                if self.respect_missions { "true" } else { "false" },
            ),
            (KEY_CYCLE_SPEED, self.cycle_speed.as_str()),
            (KEY_CLIMATE_PRESET, self.climate_preset.as_str()),
            (
                KEY_NOTIFICATIONS,
                if self.notifications { "true" } else { "false" },
            ),
        ]
    }

    /// Reconstruct settings from any key-value lookup closure (such as `g.store().get(k)`).
    pub fn from_lookup<'a, F>(mut get: F) -> Self
    where
        F: FnMut(&str) -> Option<String>,
    {
        let mut s = Self::default();
        if let Some(v) = get(KEY_ENABLED) {
            s.enabled = parse_bool_str(&v, s.enabled);
        }
        if let Some(v) = get(KEY_RESPECT_MISSIONS) {
            s.respect_missions = parse_bool_str(&v, s.respect_missions);
        }
        if let Some(v) = get(KEY_CYCLE_SPEED) {
            s.cycle_speed = CycleSpeed::parse(&v);
        }
        if let Some(v) = get(KEY_CLIMATE_PRESET) {
            s.climate_preset = ClimatePreset::parse(&v);
        }
        if let Some(v) = get(KEY_NOTIFICATIONS) {
            s.notifications = parse_bool_str(&v, s.notifications);
        }
        s
    }
}

fn parse_bool_str(s: &str, default: bool) -> bool {
    let t = s.trim();
    if t.eq_ignore_ascii_case("true") || t == "1" || t.eq_ignore_ascii_case("on") {
        true
    } else if t.eq_ignore_ascii_case("false") || t == "0" || t.eq_ignore_ascii_case("off") {
        false
    } else {
        default
    }
}

/// Deterministic `SplitMix64` PRNG (zero-dependency, `no_std`).
#[derive(Clone, Copy, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub const fn new(seed: u64) -> Self {
        // Avoid zero-seed degeneracy by mixing with golden ratio constant.
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_u32(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() % (bound as u64)) as u32
    }
}

/// Whether the game clock hour is dawn/night (22:00..=23:59 or 00:00..=07:59), when Florida
/// coastal mist and fog naturally form.
pub const fn is_dawn_or_night(hour: u32) -> bool {
    hour >= 22 || hour <= 7
}

/// Returns the weighted adjacent Markov transitions for `(current, preset, hour_of_day, consecutive_sunny)`.
///
/// Design invariant: every transition moves to an adjacent meteorological state!
/// For example, `Sunny`/`Clear` NEVER jump directly to `Rain`, `Thunder`, `Thunderstorm`,
/// or `Hurricane` — they must build through `Clouds` -> `Overcast` -> `Drizzle`/`Shower`/`Rain`.
pub fn transition_weights(
    current: WeatherKind,
    preset: ClimatePreset,
    hour: u32,
    consecutive_sunny: u8,
) -> [(WeatherKind, u32); 6] {
    use WeatherKind::*;
    let fog_time = is_dawn_or_night(hour);

    // Base Leonida Balanced transition neighborhood (up to 6 neighbors; 0 weight = unused).
    let mut table: [(WeatherKind, u32); 6] = match current {
        Sunny => [
            (Clear, 22),
            (Clouds, 58),
            (Misty, if fog_time { 12 } else { 0 }),
            (Sunny, 8),
            (Overcast, 0),
            (Fog, 0),
        ],
        Clear => [
            (Sunny, 20),
            (Clouds, 56),
            (Misty, if fog_time { 16 } else { 0 }),
            (Clear, 8),
            (Overcast, 0),
            (Fog, 0),
        ],
        Misty => [
            (Fog, if fog_time { 30 } else { 0 }),
            (Clouds, 35),
            (Clear, 25),
            (Sunny, 10),
            (Overcast, 0),
            (Drizzle, 0),
        ],
        Fog => [
            (Misty, 42),
            (Clouds, 28),
            (Overcast, 18),
            (Clear, 12),
            (Sunny, 0),
            (Drizzle, 0),
        ],
        Clouds => [
            (Overcast, 38),
            (Sunny, 26),
            (Clear, 18),
            (Drizzle, 12),
            (Misty, if fog_time { 6 } else { 0 }),
            (Shower, 0),
        ],
        Overcast => [
            (DarkOvercast, 26),
            (Drizzle, 24),
            (Shower, 18),
            (Clouds, 26),
            (Fog, if fog_time { 6 } else { 0 }),
            (Rain, 0),
        ],
        DarkOvercast => [
            (Rain, 32),
            (Shower, 24),
            (Drizzle, 16),
            (Thunder, 14),
            (Overcast, 14),
            (Clouds, 0),
        ],
        Drizzle => [
            (Overcast, 32),
            (Shower, 28),
            (Rain, 20),
            (Clouds, 20),
            (DarkOvercast, 0),
            (Thunder, 0),
        ],
        Shower => [
            (Rain, 30),
            (Overcast, 28),
            (Drizzle, 18),
            (Clouds, 16),
            (Thunder, 8),
            (DarkOvercast, 0),
        ],
        Rain => [
            (Shower, 28),
            (Thunder, 24),
            (Thunderstorm, 16),
            (DarkOvercast, 18),
            (Overcast, 14),
            (Drizzle, 0),
        ],
        Thunder => [
            (Thunderstorm, 34),
            (Rain, 30),
            (DarkOvercast, 20),
            (Shower, 16),
            (Overcast, 0),
            (Hurricane, 0),
        ],
        Thunderstorm => [
            (Rain, 42),
            (Thunder, 26),
            (DarkOvercast, 24),
            (Hurricane, 8),
            (Shower, 0),
            (Overcast, 0),
        ],
        Hurricane => [
            (Thunderstorm, 50),
            (Rain, 32),
            (DarkOvercast, 18),
            (Thunder, 0),
            (Shower, 0),
            (Overcast, 0),
        ],
    };

    // Apply climate preset bias while preserving the adjacency graph (never turning 0 into >0
    // except Hurricane in TropicalStormSeason).
    match preset {
        ClimatePreset::LeonidaBalanced => {}
        ClimatePreset::TropicalStormSeason => {
            for (kind, w) in &mut table {
                if *w == 0 {
                    continue;
                }
                if kind.is_storm_or_rain() || matches!(kind, DarkOvercast | Overcast) {
                    *w = (*w * 15) / 10;
                } else if kind.is_sunny_or_clear() {
                    *w = (*w * 6) / 10;
                }
            }
            // Boost hurricane chance slightly from Thunderstorm during storm season.
            if current == Thunderstorm {
                for (kind, w) in &mut table {
                    if *kind == Hurricane {
                        *w = 18;
                    }
                }
            }
        }
        ClimatePreset::ClearCoast => {
            for (kind, w) in &mut table {
                if *w == 0 {
                    continue;
                }
                if kind.is_sunny_or_clear() || matches!(kind, Clouds) {
                    *w = (*w * 15) / 10;
                } else if matches!(kind, Thunderstorm | Thunder | Rain) {
                    *w = (*w * 5) / 10;
                } else if *kind == Hurricane {
                    *w = 0;
                }
            }
        }
    }

    // Anti-stuck-sunny safeguard: after MAX_CONSECUTIVE_SUNNY fair-weather ticks,
    // zero out Sunny/Clear candidates so we are guaranteed to build clouds (or mist at night).
    if current.is_sunny_or_clear() && consecutive_sunny >= MAX_CONSECUTIVE_SUNNY {
        for (kind, w) in &mut table {
            if kind.is_sunny_or_clear() {
                *w = 0;
            }
        }
        // Guarantee Clouds always has positive weight if everything else was 0.
        let total: u32 = table.iter().map(|&(_, w)| w).sum();
        if total == 0 {
            table[0] = (Clouds, 100);
        }
    }

    table
}

/// Picks the next natural weather state from the Markov transition table.
pub fn pick_next_weather(
    current: WeatherKind,
    preset: ClimatePreset,
    hour: u32,
    consecutive_sunny: u8,
    rng: &mut Rng,
) -> WeatherKind {
    let table = transition_weights(current, preset, hour, consecutive_sunny);
    let total: u32 = table.iter().map(|&(_, w)| w).sum();
    if total == 0 {
        return WeatherKind::Clouds;
    }
    let mut roll = rng.next_u32(total);
    for (kind, weight) in table {
        if weight == 0 {
            continue;
        }
        if roll < weight {
            return kind;
        }
        roll -= weight;
    }
    WeatherKind::Clouds
}

/// Why the dynamic weather scheduler is currently paused (if at all).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseReason {
    Active,
    Disabled,
    Mission,
    Cutscene,
    MissionAndCutscene,
    PostPauseGrace,
}

impl PauseReason {
    pub const fn label(self) -> &'static str {
        match self {
            PauseReason::Active => "Active (Freeroam)",
            PauseReason::Disabled => "Disabled",
            PauseReason::Mission => "Paused (Story Mission)",
            PauseReason::Cutscene => "Paused (Cutscene)",
            PauseReason::MissionAndCutscene => "Paused (Mission + Cutscene)",
            PauseReason::PostPauseGrace => "Resuming (Grace Period)",
        }
    }

    pub const fn is_paused(self) -> bool {
        !matches!(self, PauseReason::Active)
    }
}

/// Output of one scheduler tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TickAction {
    /// Do nothing on this tick.
    NoOp,
    /// Smoothly blend from `from` (a weather hash) to `target` over `blend_seconds`, driven by
    /// the mod (`SET_CURR_WEATHER_STATE` every [`BLEND_STEP_MS`]). Not `SET_WEATHER_TYPE_OVERTIME`:
    /// in 1.0.2.1 that blend always hands the weather back to the game's (stuck Sunny) cycle when
    /// it finishes, and one started while a weather is held is dropped at its end.
    BlendTo {
        from: u32,
        target: WeatherKind,
        blend_seconds: f32,
    },
    /// The blend to `target` finished: hold it (`Game::set_weather`) so the game's cycle (stuck
    /// on Sunny) can't take the weather back before the next scheduled transition.
    Hold { target: WeatherKind },
    /// Freeroam resumed after a mission/cutscene with weather stuck on sunny/clear:
    /// clear stuck persist so the game's weather engine unlocks cleanly.
    ClearStuckOnResume,
}

/// Live runtime state of the weather scheduler (100% pure & host-testable).
#[derive(Clone, Debug)]
pub struct WeatherEngine {
    pub settings: WeatherSettings,
    pub rng: Rng,
    pub current_known: WeatherKind,
    pub last_target: Option<WeatherKind>,
    pub consecutive_sunny: u8,
    pub next_transition_ms: u64,
    pub pause_reason: PauseReason,
    pub was_paused_by_story: bool,
    pub resume_grace_until_ms: Option<u64>,
    pub transitions_applied: u32,
    /// The blend in progress, until it is locked with [`TickAction::Hold`].
    pub pending: Option<PendingBlend>,
    /// The weather the mod holds (after its last blend finished).
    pub held: Option<WeatherKind>,
    /// What `GET_CURR_WEATHER_STATE` reports while `held` is in place (the game maps some
    /// weathers to its own variants, so this is learned, not assumed).
    pub held_observed: Option<u32>,
}

/// A blend the mod started and has not locked yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PendingBlend {
    pub target: WeatherKind,
    pub started_ms: u64,
    pub blend_ms: u64,
    /// The weather (hash) the blend starts from: the held one, else what the game showed.
    pub from: u32,
}

impl WeatherEngine {
    pub fn new(settings: WeatherSettings, seed: u64, now_ms: u64) -> Self {
        let mut rng = Rng::new(seed);
        let first_wait = settings.cycle_speed.sample_interval_ms(&mut rng);
        Self {
            settings,
            rng,
            current_known: WeatherKind::Sunny,
            last_target: None,
            consecutive_sunny: 1,
            next_transition_ms: now_ms.saturating_add(first_wait),
            pause_reason: if settings.enabled {
                PauseReason::Active
            } else {
                PauseReason::Disabled
            },
            was_paused_by_story: false,
            resume_grace_until_ms: None,
            transitions_applied: 0,
            pending: None,
            held: None,
            held_observed: None,
        }
    }

    /// Forget any blend or held weather (the game owns the weather again).
    pub fn release(&mut self) {
        self.pending = None;
        self.held = None;
        self.held_observed = None;
    }

    fn begin_blend(&mut self, target: WeatherKind, now_ms: u64, blend_seconds: f32, observed_to: u32) -> TickAction {
        let from = self.held.map_or(observed_to, WeatherKind::hash);
        self.pending = Some(PendingBlend {
            target,
            started_ms: now_ms,
            blend_ms: (blend_seconds * 1000.0) as u64,
            from,
        });
        TickAction::BlendTo { from, target, blend_seconds }
    }

    /// Whether the mod's own weather state is authoritative (a blend or hold in place), so the
    /// game's reported cycle state must not overwrite `current_known`.
    fn owns_weather(&self) -> bool {
        self.pending.is_some() || self.held.is_some()
    }

    /// Reschedule the next transition from `now_ms` using the current `cycle_speed`.
    pub fn reschedule(&mut self, now_ms: u64) {
        let wait = self.settings.cycle_speed.sample_interval_ms(&mut self.rng);
        self.next_transition_ms = now_ms.saturating_add(wait);
    }

    /// Remaining seconds until the next scheduled transition (`0` if due or paused).
    pub fn seconds_until_next(&self, now_ms: u64) -> u64 {
        self.next_transition_ms.saturating_sub(now_ms) / 1000
    }

    /// Format remaining time as `"MM:SS"` (or `"Due now"`).
    pub fn countdown_label(&self, now_ms: u64) -> String {
        if self.pause_reason.is_paused() {
            return String::from("Paused");
        }
        let secs = self.seconds_until_next(now_ms);
        if secs == 0 {
            String::from("Due now")
        } else {
            let mins = secs / 60;
            let rem = secs % 60;
            format!("{mins:02}:{rem:02}")
        }
    }

    /// Force an immediate natural Markov transition (used by the menu's
    /// "Trigger Next Natural Transition Now" button & unbound hotkey).
    pub fn trigger_now(
        &mut self,
        now_ms: u64,
        observed_weather_hash: u32,
        game_hour: u32,
    ) -> (WeatherKind, f32) {
        if !self.owns_weather() {
            if let Some(k) = WeatherKind::from_hash(observed_weather_hash) {
                self.current_known = k;
            }
        }
        // When the user explicitly triggers a transition, always ensure we move to a
        // different weather if currently sunny/clear so they immediately see a change.
        let eff_sunny = if self.current_known.is_sunny_or_clear() {
            MAX_CONSECUTIVE_SUNNY
        } else {
            self.consecutive_sunny
        };
        let target = pick_next_weather(
            self.current_known,
            self.settings.climate_preset,
            game_hour,
            eff_sunny,
            &mut self.rng,
        );
        self.record_transition(target, now_ms);
        // Use a responsive blend duration (at most 20 s) for manual trigger so testing feels crisp.
        let blend = self.settings.cycle_speed.blend_seconds().min(20.0);
        self.begin_blend(target, now_ms, blend, observed_weather_hash);
        (target, blend)
    }

    fn record_transition(&mut self, target: WeatherKind, now_ms: u64) {
        if target.is_sunny_or_clear() {
            self.consecutive_sunny = self.consecutive_sunny.saturating_add(1);
        } else {
            self.consecutive_sunny = 0;
        }
        self.current_known = target;
        self.last_target = Some(target);
        self.transitions_applied = self.transitions_applied.saturating_add(1);
        self.reschedule(now_ms);
    }

    /// Evaluate one periodic tick.
    ///
    /// - `now_ms`: monotonic runtime milliseconds.
    /// - `in_mission`: whether the story mission controller script is active.
    /// - `in_cutscene`: whether a cutscene camera or animated cutscene is active.
    /// - `observed_from` / `observed_to`: hashes from `g.weather_state()`.
    /// - `game_hour`: current game clock hour (`0..=23`).
    pub fn tick(
        &mut self,
        now_ms: u64,
        in_mission: bool,
        in_cutscene: bool,
        observed_from: u32,
        observed_to: u32,
        game_hour: u32,
    ) -> TickAction {
        if !self.settings.enabled {
            self.pause_reason = PauseReason::Disabled;
            self.pending = None;
            return TickAction::NoOp;
        }
        let settled = observed_from == observed_to;

        // Sync our tracked current weather from the live game state, but only while the game owns
        // the weather: `GET_CURR_WEATHER_STATE` reports the cycle state (the stuck Sunny), not the
        // mod's overtime blend, so syncing during a blend would drag the Markov chain back to Sunny.
        if !self.owns_weather() {
            if let Some(k) = WeatherKind::from_hash(observed_to).or_else(|| WeatherKind::from_hash(observed_from)) {
                self.current_known = k;
            }
        }

        // 1. Respect active story missions and cutscenes.
        if self.settings.respect_missions && (in_mission || in_cutscene) {
            self.pause_reason = match (in_mission, in_cutscene) {
                (true, true) => PauseReason::MissionAndCutscene,
                (true, false) => PauseReason::Mission,
                (false, true) => PauseReason::Cutscene,
                (false, false) => PauseReason::Active,
            };
            self.was_paused_by_story = true;
            self.resume_grace_until_ms = None;
            // Story scripts own the weather now; re-assert the held weather on resume.
            self.pending = None;
            self.held_observed = None;
            return TickAction::NoOp;
        }

        // 2. Just returned to freeroam after a mission or cutscene: wait brief grace period,
        //    then gently release any stuck sunny override and resume natural cycling.
        if self.was_paused_by_story {
            match self.resume_grace_until_ms {
                None => {
                    self.resume_grace_until_ms = Some(now_ms.saturating_add(POST_PAUSE_GRACE_MS));
                    self.pause_reason = PauseReason::PostPauseGrace;
                    return TickAction::NoOp;
                }
                Some(until) if now_ms < until => {
                    self.pause_reason = PauseReason::PostPauseGrace;
                    return TickAction::NoOp;
                }
                Some(_) => {
                    self.was_paused_by_story = false;
                    self.resume_grace_until_ms = None;
                    self.pause_reason = PauseReason::Active;
                    // Push next transition out modestly so we don't jolt the player right on mission end.
                    if self.next_transition_ms <= now_ms.saturating_add(30_000) {
                        self.reschedule(now_ms);
                    }
                    // The mod held a weather before the story took over: blend back to it (the
                    // story's end usually hands the weather back to the stuck Sunny cycle).
                    if let Some(h) = self.held {
                        let blend = self.settings.cycle_speed.blend_seconds();
                        return self.begin_blend(h, now_ms, blend, observed_to);
                    }
                    let stuck_sunny = settled
                        && WeatherKind::from_hash(observed_from)
                            .is_some_and(WeatherKind::is_sunny_or_clear);
                    if stuck_sunny {
                        return TickAction::ClearStuckOnResume;
                    }
                    return TickAction::NoOp;
                }
            }
        }

        self.pause_reason = PauseReason::Active;

        // 3. A blend in progress: when its time is up, hold the target so the game's cycle (stuck
        //    on Sunny) can't take the weather back before the next scheduled transition.
        if let Some(p) = self.pending {
            if now_ms >= p.started_ms.saturating_add(p.blend_ms) {
                self.pending = None;
                self.held = Some(p.target);
                self.held_observed = None;
                return TickAction::Hold { target: p.target };
            }
            return TickAction::NoOp;
        }

        // 4. Holding: learn what the game reports for the held weather, and if anything (a
        //    script, the cycle) knocks it back to another settled weather, blend back to it.
        if let Some(h) = self.held {
            match self.held_observed {
                None if settled => self.held_observed = Some(observed_to),
                Some(obs) if settled && observed_to != obs => {
                    let blend = self.settings.cycle_speed.blend_seconds();
                    return self.begin_blend(h, now_ms, blend, observed_to);
                }
                _ => {}
            }
        }

        // 5. Check if our next scheduled natural weather transition is due.
        if now_ms < self.next_transition_ms {
            return TickAction::NoOp;
        }

        let target = pick_next_weather(
            self.current_known,
            self.settings.climate_preset,
            game_hour,
            self.consecutive_sunny,
            &mut self.rng,
        );
        self.record_transition(target, now_ms);
        let blend = self.settings.cycle_speed.blend_seconds();
        self.begin_blend(target, now_ms, blend, observed_to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::collections::BTreeMap;
    use alloc::string::ToString;

    #[test]
    fn sunny_never_jumps_directly_to_rain_or_storm() {
        for preset in [
            ClimatePreset::LeonidaBalanced,
            ClimatePreset::TropicalStormSeason,
            ClimatePreset::ClearCoast,
        ] {
            for hour in 0..24 {
                for consec in 0..=4 {
                    let mut rng = Rng::new(0x1234_5678 ^ ((hour as u64) << 16) ^ (consec as u64));
                    for _ in 0..200 {
                        for fair in [WeatherKind::Sunny, WeatherKind::Clear] {
                            let next = pick_next_weather(fair, preset, hour, consec, &mut rng);
                            assert!(
                                !next.is_storm_or_rain(),
                                "fair weather {fair:?} jumped straight to storm/rain {next:?} (preset={preset:?}, hour={hour})"
                            );
                            assert!(
                                !matches!(next, WeatherKind::Overcast | WeatherKind::DarkOvercast | WeatherKind::Fog),
                                "fair weather {fair:?} skipped intermediate clouds/mist to {next:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn anti_stuck_sunny_guarantees_breakout() {
        for preset in [
            ClimatePreset::LeonidaBalanced,
            ClimatePreset::TropicalStormSeason,
            ClimatePreset::ClearCoast,
        ] {
            let mut rng = Rng::new(0xDEAD_BEEF);
            for _ in 0..500 {
                let next = pick_next_weather(
                    WeatherKind::Sunny,
                    preset,
                    14, // midday
                    MAX_CONSECUTIVE_SUNNY,
                    &mut rng,
                );
                assert!(
                    !next.is_sunny_or_clear(),
                    "stuck-sunny safeguard failed for {preset:?}: stayed {next:?}"
                );
                assert_eq!(next, WeatherKind::Clouds);
            }
        }
    }

    /// A model of the game's weather as measured on 1.0.2.1: the cycle is stuck on Sunny unless a
    /// weather is held; a finished blend the mod doesn't hold goes straight back to the cycle
    /// (what `SET_WEATHER_TYPE_OVERTIME` did to 0.1.0).
    struct FakeGame {
        held: Option<u32>,
        blend: Option<(u32, u64)>,
        /// Return-to-cycle blend running after an overtime blend finished: (start, seconds).
        returning: Option<(u64, f32)>,
    }

    impl FakeGame {
        fn new() -> Self {
            Self { held: None, blend: None, returning: None }
        }
        fn observed(&self) -> u32 {
            self.held.unwrap_or(weather::SUNNY)
        }
        fn step(&mut self, now: u64) {
            if let Some((t, end)) = self.blend {
                if now >= end {
                    self.blend = None;
                    self.held = Some(t);
                    self.returning = Some((now, 0.0)); // what an overtime blend does
                }
            }
            if let Some((start, secs)) = self.returning {
                if now >= start + (secs * 1000.0) as u64 {
                    self.returning = None;
                    self.held = None; // back on the stuck cycle
                }
            }
        }
        fn apply(&mut self, now: u64, action: TickAction) {
            match action {
                TickAction::BlendTo { target, blend_seconds, .. } => {
                    self.blend = Some((target.hash(), now + (blend_seconds * 1000.0) as u64));
                }
                TickAction::Hold { target } => {
                    self.held = Some(target.hash());
                    self.blend = None;
                    self.returning = None;
                }
                TickAction::ClearStuckOnResume => {
                    self.held = None;
                    self.blend = None;
                    self.returning = None;
                }
                TickAction::NoOp => {}
            }
        }
    }

    fn run(engine: &mut WeatherEngine, game: &mut FakeGame, from: u64, to: u64, mut f: impl FnMut(u64, TickAction, u32)) {
        let mut now = from;
        while now < to {
            now += 1_000;
            game.step(now);
            let obs = game.observed();
            let act = engine.tick(now, false, false, obs, obs, ((now / 60_000) % 24) as u32);
            game.apply(now, act);
            f(now, act, game.observed());
        }
    }

    #[test]
    fn long_simulation_visits_diverse_weather_and_never_loops_sunny() {
        let mut engine = WeatherEngine::new(
            WeatherSettings {
                cycle_speed: CycleSpeed::FastDemo,
                climate_preset: ClimatePreset::LeonidaBalanced,
                ..WeatherSettings::default()
            },
            0xCAFE_BABE,
            0,
        );
        let mut game = FakeGame::new();
        let mut seen_clouds = false;
        let mut seen_rain = false;
        let mut seen_storm = false;
        let mut max_sunny_run = 0u32;
        let mut cur_sunny_run = 0u32;
        let mut blends = 0;

        run(&mut engine, &mut game, 0, 300 * 4 * 60_000, |_, act, _| {
            if let TickAction::BlendTo { target, .. } = act {
                blends += 1;
                if target.is_sunny_or_clear() {
                    cur_sunny_run += 1;
                    max_sunny_run = max_sunny_run.max(cur_sunny_run);
                } else {
                    cur_sunny_run = 0;
                }
                seen_clouds |= matches!(target, WeatherKind::Clouds | WeatherKind::Overcast);
                seen_rain |= matches!(target, WeatherKind::Drizzle | WeatherKind::Shower | WeatherKind::Rain);
                seen_storm |= matches!(target, WeatherKind::Thunder | WeatherKind::Thunderstorm);
            }
        });

        assert!(blends >= 250, "only {blends} transitions");
        assert!(seen_clouds, "simulation never visited clouds/overcast");
        assert!(seen_rain, "simulation never visited rain/showers");
        assert!(seen_storm, "simulation never visited thunder/thunderstorm");
        assert!(
            max_sunny_run <= (MAX_CONSECUTIVE_SUNNY as u32) + 1,
            "sunny run exceeded safeguard: {max_sunny_run}"
        );
    }

    /// The bug report: dark clouds form, then the weather cuts back to sunny right after. The
    /// finished blend must be held for its whole cycle, so the game never shows Sunny again
    /// until the mod's next transition picks a fair weather.
    #[test]
    fn finished_blend_is_held_until_the_next_transition() {
        let mut engine = WeatherEngine::new(WeatherSettings::default(), 0x5EED, 0);
        engine.next_transition_ms = 5_000;
        let mut game = FakeGame::new();
        let mut first: Option<(WeatherKind, u64)> = None;
        let mut held_at = None;
        let mut next_blend_at = None;
        run(&mut engine, &mut game, 0, 40 * 60_000, |now, act, obs| {
            match act {
                TickAction::BlendTo { target, .. } if first.is_none() => first = Some((target, now)),
                TickAction::BlendTo { .. } if next_blend_at.is_none() => next_blend_at = Some(now),
                TickAction::Hold { target } => {
                    if held_at.is_none() {
                        assert_eq!(Some(target), first.map(|f| f.0));
                        held_at = Some(now);
                    }
                }
                _ => {}
            }
            if let (Some((t, _)), Some(_), None) = (first, held_at, next_blend_at) {
                assert_eq!(obs, t.hash(), "held weather lost at {now} ms");
            }
        });
        let (target, started) = first.expect("no transition");
        assert!(!target.is_sunny_or_clear());
        let held = held_at.expect("blend never locked");
        let blend_ms = (CycleSpeed::Normal.blend_seconds() * 1000.0) as u64;
        assert!(held >= started + blend_ms && held <= started + blend_ms + 2_000, "held at {held}, blend {started}+{blend_ms}");
        assert!(next_blend_at.expect("no next transition") >= started + 8 * 60_000);
    }

    #[test]
    fn held_weather_is_reasserted_when_the_game_takes_it_back() {
        let mut engine = WeatherEngine::new(WeatherSettings::default(), 0x5EED, 0);
        engine.next_transition_ms = 5_000;
        let mut game = FakeGame::new();
        run(&mut engine, &mut game, 0, 120_000, |_, _, _| {});
        let held = engine.held.expect("held");
        assert_eq!(game.observed(), held.hash());
        // Something in the game clears the hold: back to the stuck cycle.
        game.held = None;
        let mut reblend = None;
        run(&mut engine, &mut game, 120_000, 300_000, |now, act, _| {
            if let TickAction::BlendTo { target, .. } = act {
                reblend.get_or_insert((now, target));
            }
        });
        let (at, target) = reblend.expect("held weather not reasserted");
        assert!(at <= 122_000);
        assert_eq!(target, held);
        assert_eq!(game.observed(), held.hash());
    }

    #[test]
    fn blends_never_clear_the_held_weather_first() {
        // A pick while holding must start from the held weather, not from the cycle's Sunny.
        let mut engine = WeatherEngine::new(WeatherSettings::default(), 1, 0);
        engine.held = Some(WeatherKind::Overcast);
        engine.held_observed = Some(weather::OVERCAST);
        engine.current_known = WeatherKind::Overcast;
        engine.next_transition_ms = 1_000;
        let act = engine.tick(1_000, false, false, weather::OVERCAST, weather::OVERCAST, 12);
        match act {
            TickAction::BlendTo { target, .. } => assert!(
                matches!(
                    target,
                    WeatherKind::DarkOvercast | WeatherKind::Drizzle | WeatherKind::Shower | WeatherKind::Clouds
                ),
                "Overcast moved to {target:?}"
            ),
            other => panic!("expected BlendTo, got {other:?}"),
        }
    }

    #[test]
    fn story_pause_then_resume_blends_back_to_held_weather() {
        let mut engine = WeatherEngine::new(WeatherSettings::default(), 3, 0);
        engine.held = Some(WeatherKind::Rain);
        engine.held_observed = Some(weather::RAIN);
        engine.next_transition_ms = 10 * 60_000;
        assert_eq!(engine.tick(1_000, true, false, weather::RAIN, weather::RAIN, 12), TickAction::NoOp);
        // Mission over, its script released the weather to the stuck Sunny cycle.
        assert_eq!(engine.tick(2_000, false, false, weather::SUNNY, weather::SUNNY, 12), TickAction::NoOp);
        let act = engine.tick(7_500, false, false, weather::SUNNY, weather::SUNNY, 12);
        assert!(matches!(act, TickAction::BlendTo { target: WeatherKind::Rain, .. }), "{act:?}");
    }

    #[test]
    fn fog_and_mist_only_form_at_dawn_or_night() {
        let mut rng = Rng::new(42);
        for _ in 0..500 {
            let day_next = pick_next_weather(WeatherKind::Clear, ClimatePreset::LeonidaBalanced, 13, 0, &mut rng);
            assert!(
                !matches!(day_next, WeatherKind::Misty | WeatherKind::Fog),
                "midday Clear should not transition to {day_next:?}"
            );
        }
        let mut saw_mist_at_night = false;
        for _ in 0..500 {
            let night_next = pick_next_weather(WeatherKind::Clear, ClimatePreset::LeonidaBalanced, 5, 0, &mut rng);
            if night_next == WeatherKind::Misty {
                saw_mist_at_night = true;
                break;
            }
        }
        assert!(saw_mist_at_night, "dawn/night Clear should occasionally transition to Misty");
    }

    #[test]
    fn mission_and_cutscene_pause_gating_and_grace_resume() {
        let mut engine = WeatherEngine::new(WeatherSettings::default(), 7, 1_000);
        // Make transition immediately due.
        engine.next_transition_ms = 1_000;

        // During mission: must pause and never override weather.
        let act = engine.tick(2_000, true, false, weather::SUNNY, weather::SUNNY, 12);
        assert_eq!(act, TickAction::NoOp);
        assert_eq!(engine.pause_reason, PauseReason::Mission);

        // During mission + cutscene: still paused.
        let act = engine.tick(3_000, true, true, weather::SUNNY, weather::SUNNY, 12);
        assert_eq!(act, TickAction::NoOp);
        assert_eq!(engine.pause_reason, PauseReason::MissionAndCutscene);

        // Freeroam resumes: enters post-pause grace period first.
        let act = engine.tick(4_000, false, false, weather::SUNNY, weather::SUNNY, 12);
        assert_eq!(act, TickAction::NoOp);
        assert_eq!(engine.pause_reason, PauseReason::PostPauseGrace);

        // Still inside 5s grace window.
        let act = engine.tick(8_000, false, false, weather::SUNNY, weather::SUNNY, 12);
        assert_eq!(act, TickAction::NoOp);
        assert_eq!(engine.pause_reason, PauseReason::PostPauseGrace);

        // Grace window finishes while stuck on Sunny: clears stuck persist and resumes active!
        let act = engine.tick(9_500, false, false, weather::SUNNY, weather::SUNNY, 12);
        assert_eq!(act, TickAction::ClearStuckOnResume);
        assert_eq!(engine.pause_reason, PauseReason::Active);
    }

    #[test]
    fn respect_missions_off_allows_cycling_during_mission() {
        let mut settings = WeatherSettings::default();
        settings.respect_missions = false;
        let mut engine = WeatherEngine::new(settings, 99, 0);
        engine.next_transition_ms = 1_000;

        let act = engine.tick(1_500, true, false, weather::SUNNY, weather::SUNNY, 15);
        assert!(matches!(act, TickAction::BlendTo { .. }));
        assert_eq!(engine.pause_reason, PauseReason::Active);
    }

    #[test]
    fn cycle_speed_intervals_and_blends_in_bounds() {
        let mut rng = Rng::new(0x1337);
        for speed in [CycleSpeed::Realistic, CycleSpeed::Normal, CycleSpeed::FastDemo] {
            let (min_ms, max_ms) = speed.interval_bounds_ms();
            assert!(min_ms < max_ms);
            assert!(speed.blend_seconds() >= 15.0 && speed.blend_seconds() <= 120.0);
            for _ in 0..100 {
                let sample = speed.sample_interval_ms(&mut rng);
                assert!(
                    (min_ms..=max_ms).contains(&sample),
                    "sample {sample} out of [{min_ms}, {max_ms}] for {speed:?}"
                );
            }
        }
    }

    #[test]
    fn store_persistence_round_trip() {
        let custom = WeatherSettings {
            enabled: false,
            respect_missions: false,
            cycle_speed: CycleSpeed::FastDemo,
            climate_preset: ClimatePreset::TropicalStormSeason,
            notifications: true,
        };
        let mut map = BTreeMap::new();
        for (k, v) in custom.to_store_pairs() {
            map.insert(k.to_string(), v.to_string());
        }
        let loaded = WeatherSettings::from_lookup(|k| map.get(k).cloned());
        assert_eq!(loaded, custom);
    }
}
