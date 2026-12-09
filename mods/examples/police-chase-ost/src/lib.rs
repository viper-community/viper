//! Police Chase OST (`viper_police_chase_ost`): automatically plays your own local MP3/WAV
//! chase music whenever you have a wanted level, with smooth fade-out when you escape, optional
//! heat-tier subfolders, and an in-game menu.
//!
//! Bring-your-own-audio: zero copyrighted audio is bundled. Drop `.mp3` or `.wav` files into
//! `mods\viper-police-chase-ost\tracks\` (or point `music_folder` to any folder on your PC via
//! VIper Launcher's Mod Settings UI or `mods/viper_police_chase_ost.toml`).
//!
//! Optional heat-tier subfolders inside your chase-music folder:
//! - `low\` (or `heat1\`, `heat2\`) — 1–2 wanted stars
//! - `mid\` (or `medium\`, `heat3\`) — 3 wanted stars
//! - `high\` (or `heat4\`, `heat5\`, `heat6\`) — 4–6 wanted stars
//!
//! Default menu key: `F10` (rebindable via `[keys] menu` in `mods/viper_police_chase_ost.toml`).

#![cfg_attr(not(test), no_std)]

extern crate alloc;

mod audio_backend;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use audio_backend::{
    ensure_dir_all, is_absolute_windows_path, is_audio_available, join_path, mci_is_playing,
    mci_play, mci_set_volume, mci_shutdown, mci_stop_and_close, normalize_dir, resolve_game_dir,
    scan_audio_dir, short_display_path, Track,
};
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Flow, Game, Key, Mod, Result};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(not(test))]
macro_rules! mod_log {
    ($($arg:tt)*) => {
        viper::log!($($arg)*);
    };
}

#[cfg(test)]
macro_rules! mod_log {
    ($($arg:tt)*) => {};
}
const DEFAULT_FOLDER: &str = "mods\\viper-police-chase-ost\\tracks";
const TICK_MS: u64 = 100;
const STATUS_POLL_MS: u64 = 500;

const PAGE_MAIN: u32 = 0;
const PAGE_VOLUME: u32 = 1;
const PAGE_FADE: u32 = 2;
const PAGE_TRACKS: u32 = 3;

const ROW_STATUS: usize = 0;
const ROW_ENABLED: usize = 1;
const ROW_SKIP: usize = 2;
const ROW_TEST: usize = 3;
const ROW_VOLUME: usize = 4;
const ROW_FADE: usize = 5;
const ROW_SHUFFLE: usize = 6;
const ROW_HEAT_TIERS: usize = 7;
const ROW_TOASTS: usize = 8;
const ROW_TRACKS: usize = 9;
const ROW_RELOAD: usize = 10;

const VOLUME_PRESETS: &[u8] = &[0, 15, 30, 50, 65, 80, 90, 100];
const FADE_PRESETS_MS: &[u64] = &[500, 1000, 2000, 2500, 4000, 6000, 8000];

#[cfg(not(test))]
viper::register!(register);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeatTier {
    General,
    Low,
    Mid,
    High,
}

impl HeatTier {
    fn from_wanted(wanted: u32) -> Self {
        match wanted {
            0 => Self::General,
            1..=2 => Self::Low,
            3 => Self::Mid,
            _ => Self::High,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::General => "All",
            Self::Low => "Low (1-2*)",
            Self::Mid => "Mid (3*)",
            Self::High => "High (4+*)",
        }
    }
}

trait AudioOps {
    fn is_available(&self) -> bool;
    fn play(&mut self, path: &str, volume_pct: u8) -> core::result::Result<(), u32>;
    fn stop_and_close(&mut self);
    fn set_volume(&mut self, volume_pct: u8) -> core::result::Result<(), u32>;
    fn is_playing(&mut self) -> bool;
}

struct SystemAudio;

impl AudioOps for SystemAudio {
    fn is_available(&self) -> bool {
        is_audio_available()
    }

    fn play(&mut self, path: &str, volume_pct: u8) -> core::result::Result<(), u32> {
        mci_play(path, volume_pct)
    }

    fn stop_and_close(&mut self) {
        mci_stop_and_close();
    }

    fn set_volume(&mut self, volume_pct: u8) -> core::result::Result<(), u32> {
        mci_set_volume(volume_pct)
    }

    fn is_playing(&mut self) -> bool {
        mci_is_playing()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaybackPhase {
    Idle,
    Playing {
        manual_test: bool,
        tier: HeatTier,
        last_status_check_ms: u64,
    },
    FadingOut {
        tier: HeatTier,
        started_ms: u64,
        start_volume: u8,
        last_applied_volume: u8,
    },
}

#[derive(Default)]
struct TrackLibrary {
    resolved_dir: String,
    display_dir: String,
    general: Vec<Track>,
    low: Vec<Track>,
    mid: Vec<Track>,
    high: Vec<Track>,
    /// All unique tracks across root + heat subfolders (for browsing and fallback).
    all: Vec<Track>,
}

impl TrackLibrary {
    fn total_count(&self) -> usize {
        self.all.len()
    }

    fn pool_for(&self, tier: HeatTier, use_heat_tiers: bool) -> &[Track] {
        if use_heat_tiers {
            let tier_pool: &[Track] = match tier {
                HeatTier::Low => &self.low,
                HeatTier::Mid => &self.mid,
                HeatTier::High => &self.high,
                HeatTier::General => &self.general,
            };
            if !tier_pool.is_empty() {
                return tier_pool;
            }
        }
        if !self.general.is_empty() {
            &self.general
        } else {
            &self.all
        }
    }

    fn has_dedicated_tier(&self, tier: HeatTier) -> bool {
        match tier {
            HeatTier::Low => !self.low.is_empty(),
            HeatTier::Mid => !self.mid.is_empty(),
            HeatTier::High => !self.high.is_empty(),
            HeatTier::General => false,
        }
    }
}

struct State {
    enabled: bool,
    music_folder: String,
    volume: u8,
    fade_out_ms: u64,
    shuffle: bool,
    heat_tiers: bool,
    toasts: bool,

    library: TrackLibrary,
    phase: PlaybackPhase,
    current_track: Option<Track>,
    seq_cursor: usize,
    rng: u64,
    last_wanted: u32,
    empty_warned: bool,
    audio_unavailable_warned: bool,

    /// Filtered indices into `library.all` when the Track List submenu is open.
    browse_indices: Vec<usize>,
}

impl State {
    fn new() -> Self {
        Self {
            enabled: true,
            music_folder: DEFAULT_FOLDER.to_string(),
            volume: 80,
            fade_out_ms: 2500,
            shuffle: true,
            heat_tiers: true,
            toasts: true,

            library: TrackLibrary::default(),
            phase: PlaybackPhase::Idle,
            current_track: None,
            seq_cursor: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            last_wanted: 0,
            empty_warned: false,
            audio_unavailable_warned: false,

            browse_indices: Vec::new(),
        }
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        if x == 0 {
            x = 0xD1B5_4A32_D192_ED03;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn seed_rng(&mut self, seed: u64) {
        self.rng ^= seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5_5A5A_F0F0_0F0F;
        let _ = self.next_rand();
    }

    fn load_settings(&mut self, g: &Game<'_>) {
        let s = g.settings();
        if let Some(b) = s.get_bool("enabled") {
            self.enabled = b;
        }
        if let Some(folder) = s.get("music_folder") {
            let trimmed = folder.trim();
            if !trimmed.is_empty() {
                self.music_folder = trimmed.to_string();
            }
        }
        if let Some(v) = s.get_u64("volume") {
            self.volume = v.min(100) as u8;
        }
        if let Some(ms) = s.get_u64("fade_out_ms") {
            self.fade_out_ms = ms.clamp(0, 15_000);
        }
        if let Some(b) = s.get_bool("shuffle") {
            self.shuffle = b;
        }
        if let Some(b) = s.get_bool("heat_tiers") {
            self.heat_tiers = b;
        }
        if let Some(b) = s.get_bool("toasts") {
            self.toasts = b;
        }
    }

    fn save_settings(&self, g: &Game<'_>) {
        let s = g.settings();
        let _ = s.set("enabled", if self.enabled { "true" } else { "false" });
        let _ = s.set("music_folder", &self.music_folder);
        let _ = s.set("volume", &format!("{}", self.volume));
        let _ = s.set("fade_out_ms", &format!("{}", self.fade_out_ms));
        let _ = s.set("shuffle", if self.shuffle { "true" } else { "false" });
        let _ = s.set("heat_tiers", if self.heat_tiers { "true" } else { "false" });
        let _ = s.set("toasts", if self.toasts { "true" } else { "false" });
        let _ = s.save();
    }

    fn resolve_folder_path(&self) -> (String, Option<String>) {
        let game_dir = resolve_game_dir();
        let norm = normalize_dir(&self.music_folder);
        let resolved = if norm.is_empty() {
            match game_dir.as_deref() {
                Some(gd) => join_path(gd, DEFAULT_FOLDER),
                None => DEFAULT_FOLDER.to_string(),
            }
        } else if is_absolute_windows_path(&norm) {
            norm
        } else {
            let rel = norm.trim_start_matches('\\');
            let rel = if rel.is_empty() { DEFAULT_FOLDER } else { rel };
            match game_dir.as_deref() {
                Some(gd) => join_path(gd, rel),
                None => rel.to_string(),
            }
        };
        (resolved, game_dir)
    }

    fn reload_library(&mut self) -> usize {
        let (resolved, game_dir) = self.resolve_folder_path();
        // Auto-create the default persistent tracks folder (`<game>\mods\viper-police-chase-ost\tracks\`)
        // if missing so users never have to create it manually.
        let norm_cfg = normalize_dir(&self.music_folder);
        let rel_cfg = norm_cfg.trim_start_matches('\\');
        if rel_cfg.is_empty() || rel_cfg.eq_ignore_ascii_case(DEFAULT_FOLDER) {
            ensure_dir_all(&resolved);
        }

        let display_dir = short_display_path(&resolved, game_dir.as_deref());
        let general = scan_audio_dir(&resolved);

        let mut low = Vec::new();
        for sub in ["low", "heat1", "heat2"] {
            low.extend(scan_audio_dir(&join_path(&resolved, sub)));
        }
        let mut mid = Vec::new();
        for sub in ["mid", "medium", "heat3"] {
            mid.extend(scan_audio_dir(&join_path(&resolved, sub)));
        }
        let mut high = Vec::new();
        for sub in ["high", "heat4", "heat5", "heat6"] {
            high.extend(scan_audio_dir(&join_path(&resolved, sub)));
        }

        let mut all = Vec::new();
        for list in [&general, &low, &mid, &high] {
            for t in list {
                if !all.iter().any(|existing: &Track| existing.path.eq_ignore_ascii_case(&t.path)) {
                    all.push(t.clone());
                }
            }
        }

        let total = all.len();
        self.library = TrackLibrary {
            resolved_dir: resolved,
            display_dir,
            general,
            low,
            mid,
            high,
            all,
        };
        self.empty_warned = false;
        mod_log!(
            "police-chase-ost v{VERSION}: loaded {total} track(s) from {} (root={}, low={}, mid={}, high={})",
            self.library.resolved_dir,
            self.library.general.len(),
            self.library.low.len(),
            self.library.mid.len(),
            self.library.high.len(),
        );
        total
    }

    fn pick_track(&mut self, tier: HeatTier) -> Option<Track> {
        let rand_val = if self.shuffle {
            self.next_rand() as usize
        } else {
            0
        };
        let pool = self.library.pool_for(tier, self.heat_tiers);
        if pool.is_empty() {
            return None;
        }
        if pool.len() == 1 {
            return Some(pool[0].clone());
        }
        let current_path = self.current_track.as_ref().map(|t| t.path.as_str());
        if self.shuffle {
            let len = pool.len();
            let mut idx = rand_val % len;
            if current_path.is_some_and(|p| pool[idx].path.eq_ignore_ascii_case(p)) {
                idx = (idx + 1) % len;
            }
            Some(pool[idx].clone())
        } else {
            let idx = self.seq_cursor % pool.len();
            let chosen = pool[idx].clone();
            self.seq_cursor = idx.wrapping_add(1);
            Some(chosen)
        }
    }

    fn start_track(
        &mut self,
        g: &Game<'_>,
        track: Track,
        tier: HeatTier,
        manual_test: bool,
    ) -> bool {
        let mut audio = SystemAudio;
        let now = g.now_ms();
        self.start_track_with(now, track, tier, manual_test, &mut audio, &mut |msg| {
            let _ = g.notify(msg);
        })
    }

    fn start_track_with(
        &mut self,
        now_ms: u64,
        track: Track,
        tier: HeatTier,
        manual_test: bool,
        audio: &mut impl AudioOps,
        notify: &mut impl FnMut(&str),
    ) -> bool {
        if !audio.is_available() {
            if !self.audio_unavailable_warned {
                self.audio_unavailable_warned = true;
                mod_log!("police-chase-ost: winmm.dll!mciSendStringW unavailable");
                notify("Police Chase OST: Windows audio (winmm.dll) unavailable");
            }
            return false;
        }

        // Always stop and close any currently active track before starting a new one so two
        // tracks can never overlap even during rapid wanted-level transitions.
        audio.stop_and_close();

        match audio.play(&track.path, self.volume) {
            Ok(()) => {
                mod_log!(
                    "police-chase-ost: playing \"{}\" (vol={}%, tier={}, test={})",
                    track.title,
                    self.volume,
                    tier.label(),
                    manual_test
                );
                if self.toasts {
                    let prefix = if manual_test {
                        "Chase OST (Test)"
                    } else {
                        "Chase OST"
                    };
                    notify(&format!("{prefix}: {}", track.title));
                }
                self.current_track = Some(track);
                self.phase = PlaybackPhase::Playing {
                    manual_test,
                    tier,
                    last_status_check_ms: now_ms,
                };
                true
            }
            Err(code) => {
                mod_log!(
                    "police-chase-ost: mciSendStringW failed (err={code}) for {}",
                    track.path
                );
                self.stop_immediately_with(audio);
                false
            }
        }
    }

    fn play_next(&mut self, g: &Game<'_>, tier: HeatTier, manual_test: bool) -> bool {
        let mut audio = SystemAudio;
        let now = g.now_ms();
        self.play_next_with(now, tier, manual_test, false, &mut audio, &mut |msg| {
            let _ = g.notify(msg);
        })
    }

    fn play_next_with(
        &mut self,
        now_ms: u64,
        tier: HeatTier,
        manual_test: bool,
        skip_if_same_track: bool,
        audio: &mut impl AudioOps,
        notify: &mut impl FnMut(&str),
    ) -> bool {
        let Some(track) = self.pick_track(tier) else {
            if !self.empty_warned {
                self.empty_warned = true;
                notify(&format!(
                    "Police Chase OST: No MP3/WAV tracks in {}",
                    self.library.display_dir
                ));
            }
            return false;
        };
        if skip_if_same_track
            && matches!(self.phase, PlaybackPhase::Playing { .. })
            && self
                .current_track
                .as_ref()
                .is_some_and(|cur| cur.path.eq_ignore_ascii_case(&track.path))
        {
            self.phase = PlaybackPhase::Playing {
                manual_test,
                tier,
                last_status_check_ms: now_ms,
            };
            return true;
        }
        self.start_track_with(now_ms, track, tier, manual_test, audio, notify)
    }

    fn begin_fade_out(&mut self, now_ms: u64) {
        let mut audio = SystemAudio;
        self.begin_fade_out_with(now_ms, &mut audio);
    }

    fn begin_fade_out_with(&mut self, now_ms: u64, audio: &mut impl AudioOps) {
        if self.fade_out_ms == 0 || self.volume == 0 {
            self.stop_immediately_with(audio);
            return;
        }
        let (tier, start_vol) = match self.phase {
            PlaybackPhase::FadingOut {
                tier,
                last_applied_volume,
                ..
            } => (tier, last_applied_volume),
            PlaybackPhase::Playing { tier, .. } => (tier, self.volume),
            PlaybackPhase::Idle => return,
        };
        self.phase = PlaybackPhase::FadingOut {
            tier,
            started_ms: now_ms,
            start_volume: start_vol,
            last_applied_volume: start_vol,
        };
    }

    fn stop_immediately(&mut self) {
        let mut audio = SystemAudio;
        self.stop_immediately_with(&mut audio);
    }

    fn stop_immediately_with(&mut self, audio: &mut impl AudioOps) {
        audio.stop_and_close();
        self.phase = PlaybackPhase::Idle;
        self.current_track = None;
    }

    fn set_volume(&mut self, g: &Game<'_>, vol: u8) {
        self.volume = vol.min(100);
        if matches!(self.phase, PlaybackPhase::Playing { .. }) {
            let _ = mci_set_volume(self.volume);
        }
        self.save_settings(g);
    }

    fn tick(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        let wanted = g.player().and_then(|p| p.wanted_level()).unwrap_or(0);
        let mut audio = SystemAudio;
        self.tick_with(now, wanted, &mut audio, &mut |msg| {
            let _ = g.notify(msg);
        });
    }

    fn tick_with(
        &mut self,
        now: u64,
        wanted: u32,
        audio: &mut impl AudioOps,
        notify: &mut impl FnMut(&str),
    ) {
        self.last_wanted = wanted;

        // If disabled and not in manual test mode, fade out / stop.
        if !self.enabled {
            if let PlaybackPhase::Playing { manual_test: false, .. } = self.phase {
                self.begin_fade_out_with(now, audio);
            }
        }

        match self.phase {
            PlaybackPhase::Idle => {
                if self.enabled && wanted > 0 {
                    let tier = HeatTier::from_wanted(wanted);
                    self.play_next_with(now, tier, false, false, audio, notify);
                }
            }
            PlaybackPhase::Playing {
                manual_test,
                tier,
                last_status_check_ms,
            } => {
                if !manual_test && wanted == 0 {
                    // Player escaped! Smoothly fade out.
                    self.begin_fade_out_with(now, audio);
                    return;
                }

                // If wanted level changed into a different heat tier that has dedicated tracks, switch!
                if !manual_test && self.heat_tiers && wanted > 0 {
                    let new_tier = HeatTier::from_wanted(wanted);
                    if new_tier != tier && self.library.has_dedicated_tier(new_tier) {
                        self.play_next_with(now, new_tier, false, true, audio, notify);
                        return;
                    }
                }

                // Periodically check whether MCI finished playing the current track.
                if now.saturating_sub(last_status_check_ms) >= STATUS_POLL_MS {
                    if !audio.is_playing() {
                        let next_tier = if manual_test {
                            HeatTier::General
                        } else {
                            HeatTier::from_wanted(wanted)
                        };
                        if !self.play_next_with(now, next_tier, manual_test, false, audio, notify) {
                            self.stop_immediately_with(audio);
                        }
                    } else {
                        self.phase = PlaybackPhase::Playing {
                            manual_test,
                            tier,
                            last_status_check_ms: now,
                        };
                    }
                }
            }
            PlaybackPhase::FadingOut {
                tier: fading_tier,
                started_ms,
                start_volume,
                last_applied_volume,
            } => {
                // If the player gets a wanted level again mid-fade, smoothly cancel fade and resume
                // (or switch cleanly to the new tier if it has dedicated tracks).
                if self.enabled && wanted > 0 {
                    let new_tier = HeatTier::from_wanted(wanted);
                    if self.heat_tiers
                        && new_tier != fading_tier
                        && self.library.has_dedicated_tier(new_tier)
                    {
                        self.play_next_with(now, new_tier, false, true, audio, notify);
                    } else {
                        let _ = audio.set_volume(self.volume);
                        self.phase = PlaybackPhase::Playing {
                            manual_test: false,
                            tier: new_tier,
                            last_status_check_ms: now,
                        };
                    }
                    return;
                }

                let elapsed = now.saturating_sub(started_ms);
                if elapsed >= self.fade_out_ms || self.fade_out_ms == 0 {
                    self.stop_immediately_with(audio);
                    return;
                }

                let remaining_num = self.fade_out_ms.saturating_sub(elapsed);
                let target_vol = ((start_volume as u64) * remaining_num / self.fade_out_ms) as u8;
                if target_vol != last_applied_volume {
                    let _ = audio.set_volume(target_vol);
                    self.phase = PlaybackPhase::FadingOut {
                        tier: fading_tier,
                        started_ms,
                        start_volume,
                        last_applied_volume: target_vol,
                    };
                }
            }
        }
    }

    fn status_summary(&self) -> (String, String) {
        let count = self.library.total_count();
        match self.phase {
            PlaybackPhase::Idle => (
                format!("Idle ({count} track{})", if count == 1 { "" } else { "s" }),
                format!("Wanted: {}*", self.last_wanted),
            ),
            PlaybackPhase::Playing { manual_test, .. } => {
                let title = self
                    .current_track
                    .as_ref()
                    .map(|t| t.title.as_str())
                    .unwrap_or("Unknown");
                let tag = if manual_test { "Test" } else { "Playing" };
                (format!("{tag}: {title}"), format!("{}%", self.volume))
            }
            PlaybackPhase::FadingOut {
                last_applied_volume,
                ..
            } => (
                "Fading out...".to_string(),
                format!("{last_applied_volume}%"),
            ),
        }
    }

    fn main_rows(&self) -> Vec<Row> {
        let (status_label, status_detail) = self.status_summary();
        let is_testing = matches!(
            self.phase,
            PlaybackPhase::Playing {
                manual_test: true,
                ..
            }
        );
        let fade_sec_tenths = self.fade_out_ms / 100;
        let fade_str = format!("{}.{}s", fade_sec_tenths / 10, fade_sec_tenths % 10);

        vec![
            Row::action(status_label)
                .detail(status_detail)
                .description(format!("Folder: {}", self.library.display_dir)),
            Row::toggle("Enabled", self.enabled)
                .description("Automatically play chase music when you have a wanted level."),
            Row::action("Skip Track")
                .detail(if matches!(self.phase, PlaybackPhase::Idle) {
                    "Idle"
                } else {
                    "Next"
                })
                .description("Jump immediately to the next track."),
            Row::action(if is_testing {
                "Stop Test Playback"
            } else {
                "Test Playback"
            })
            .detail(if is_testing { "Playing" } else { "Preview" })
            .description("Preview your chase music right now without a wanted level."),
            Row::submenu("Volume")
                .detail(format!("{}%", self.volume))
                .description("Set chase music playback volume."),
            Row::submenu("Fade-Out Duration")
                .detail(fade_str)
                .description("How long the music fades out after escaping the police."),
            Row::toggle("Shuffle Mode", self.shuffle)
                .description("Pick tracks randomly (ON) or play in alphabetical order (OFF)."),
            Row::toggle("Heat-Tier Subfolders", self.heat_tiers)
                .description("Use optional low/, mid/, high/ subfolders based on wanted stars."),
            Row::toggle("Track Notifications", self.toasts)
                .description("Show a brief HUD notification when a chase track starts."),
            Row::submenu("Browse Tracks")
                .detail(format!("{}", self.library.total_count()))
                .description("List all loaded MP3/WAV tracks and preview any of them."),
            Row::action("Reload Music Folder")
                .detail(format!("{} found", self.library.total_count()))
                .description("Rescan the chase-music folder for newly added MP3/WAV files."),
        ]
    }

    fn volume_rows(&self) -> Vec<Row> {
        VOLUME_PRESETS
            .iter()
            .map(|&v| {
                let mut row = Row::action(format!("{v}%"));
                if v == self.volume {
                    row = row.detail("Current");
                }
                row
            })
            .collect()
    }

    fn fade_rows(&self) -> Vec<Row> {
        FADE_PRESETS_MS
            .iter()
            .map(|&ms| {
                let tenths = ms / 100;
                let mut row = Row::action(format!("{}.{} seconds", tenths / 10, tenths % 10));
                if ms == self.fade_out_ms {
                    row = row.detail("Current");
                }
                row
            })
            .collect()
    }

    fn track_rows(&mut self, query: &str) -> Vec<Row> {
        let q = query.trim().to_ascii_lowercase();
        self.browse_indices.clear();
        let mut rows = Vec::new();
        for (idx, t) in self.library.all.iter().enumerate() {
            if !q.is_empty() && !t.title.to_ascii_lowercase().contains(&q) {
                continue;
            }
            self.browse_indices.push(idx);
            let playing = self
                .current_track
                .as_ref()
                .is_some_and(|cur| cur.path.eq_ignore_ascii_case(&t.path));
            let mut row = Row::action(&t.title).description(&t.path);
            if playing {
                row = row.detail("Playing");
            }
            rows.push(row);
        }
        if rows.is_empty() {
            rows.push(
                Row::action("No tracks found")
                    .detail("0")
                    .description(format!(
                        "Add .mp3 or .wav files to {}",
                        self.library.display_dir
                    )),
            );
        }
        rows
    }
}

struct ChaseMenu {
    state: Rc<RefCell<State>>,
}

impl MenuHandler for ChaseMenu {
    fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
        let rows = self.state.borrow().main_rows();
        Ok(Page::new(PAGE_MAIN, "Police Chase OST", rows))
    }

    fn tick(&mut self, _g: &Game<'_>, menu: &mut Menu) {
        if let Some(page) = menu.page_mut() {
            if page.id == PAGE_MAIN {
                let rows = self.state.borrow().main_rows();
                page.set_rows(rows);
            }
        }
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Search { page: PAGE_TRACKS, text } => {
                let rows = self.state.borrow_mut().track_rows(&text);
                if let Some(p) = menu.page_mut() {
                    p.set_rows(rows);
                }
            }
            Event::Selected { page: PAGE_MAIN, row } => match row {
                ROW_STATUS => {
                    let msg = {
                        let st = self.state.borrow();
                        format!(
                            "Chase OST v{VERSION}: {} track(s) in {}",
                            st.library.total_count(),
                            st.library.display_dir
                        )
                    };
                    let _ = g.notify(&msg);
                }
                ROW_ENABLED => {
                    let mut st = self.state.borrow_mut();
                    st.enabled = !st.enabled;
                    if !st.enabled {
                        st.begin_fade_out(g.now_ms());
                    }
                    st.save_settings(g);
                    let on = st.enabled;
                    drop(st);
                    let _ = g.notify(if on {
                        "Police Chase OST: ON"
                    } else {
                        "Police Chase OST: OFF"
                    });
                }
                ROW_SKIP => {
                    let mut st = self.state.borrow_mut();
                    let manual = matches!(
                        st.phase,
                        PlaybackPhase::Playing {
                            manual_test: true,
                            ..
                        }
                    );
                    let tier = if manual {
                        HeatTier::General
                    } else {
                        HeatTier::from_wanted(st.last_wanted)
                    };
                    let test_mode = manual || st.last_wanted == 0;
                    st.play_next(g, tier, test_mode);
                }
                ROW_TEST => {
                    let mut st = self.state.borrow_mut();
                    let is_testing = matches!(
                        st.phase,
                        PlaybackPhase::Playing {
                            manual_test: true,
                            ..
                        }
                    );
                    if is_testing {
                        st.stop_immediately();
                        drop(st);
                        let _ = g.notify("Police Chase OST: Test playback stopped");
                    } else {
                        st.play_next(g, HeatTier::General, true);
                    }
                }
                ROW_VOLUME => {
                    let rows = self.state.borrow().volume_rows();
                    menu.push(Page::new(PAGE_VOLUME, "Chase Volume", rows));
                    return Ok(());
                }
                ROW_FADE => {
                    let rows = self.state.borrow().fade_rows();
                    menu.push(Page::new(PAGE_FADE, "Fade-Out Duration", rows));
                    return Ok(());
                }
                ROW_SHUFFLE => {
                    let mut st = self.state.borrow_mut();
                    st.shuffle = !st.shuffle;
                    st.save_settings(g);
                }
                ROW_HEAT_TIERS => {
                    let mut st = self.state.borrow_mut();
                    st.heat_tiers = !st.heat_tiers;
                    st.save_settings(g);
                }
                ROW_TOASTS => {
                    let mut st = self.state.borrow_mut();
                    st.toasts = !st.toasts;
                    st.save_settings(g);
                }
                ROW_TRACKS => {
                    let rows = self.state.borrow_mut().track_rows("");
                    menu.push(Page::new(PAGE_TRACKS, "Chase Tracks", rows).with_search());
                    return Ok(());
                }
                ROW_RELOAD => {
                    let (count, dir) = {
                        let mut st = self.state.borrow_mut();
                        let count = st.reload_library();
                        (count, st.library.display_dir.clone())
                    };
                    let _ = g.notify(&format!("Police Chase OST: {count} track(s) in {dir}"));
                }
                _ => {}
            },
            Event::Selected {
                page: PAGE_VOLUME,
                row,
            } => {
                if let Some(&vol) = VOLUME_PRESETS.get(row) {
                    self.state.borrow_mut().set_volume(g, vol);
                    let rows = self.state.borrow().volume_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                    let _ = g.notify(&format!("Chase OST Volume: {vol}%"));
                }
            }
            Event::Selected {
                page: PAGE_FADE,
                row,
            } => {
                if let Some(&ms) = FADE_PRESETS_MS.get(row) {
                    {
                        let mut st = self.state.borrow_mut();
                        st.fade_out_ms = ms;
                        st.save_settings(g);
                    }
                    let rows = self.state.borrow().fade_rows();
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            Event::Selected {
                page: PAGE_TRACKS,
                row,
            } => {
                let maybe_track = {
                    let st = self.state.borrow();
                    st.browse_indices
                        .get(row)
                        .and_then(|&idx| st.library.all.get(idx).cloned())
                };
                if let Some(track) = maybe_track {
                    self.state
                        .borrow_mut()
                        .start_track(g, track, HeatTier::General, true);
                    let q = menu
                        .page_mut()
                        .and_then(|p| p.search.clone())
                        .unwrap_or_default();
                    let rows = self.state.borrow_mut().track_rows(&q);
                    if let Some(p) = menu.page_mut() {
                        p.set_rows(rows);
                    }
                }
            }
            _ => {}
        }

        if let Some(page) = menu.page_mut() {
            if page.id == PAGE_MAIN {
                let rows = self.state.borrow().main_rows();
                page.set_rows(rows);
            }
        }
        Ok(())
    }
}

fn register(m: &mut Mod) {
    m.author("VIper Community")
        .description("Dynamic local MP3/WAV chase soundtrack triggered by wanted level with smooth fade-out");

    let state = Rc::new(RefCell::new(State::new()));

    // Read initial `[mod]` config overrides (if present before settings.toml loads).
    {
        let mut st = state.borrow_mut();
        if let Some(b) = m.setting_bool("enabled") {
            st.enabled = b;
        }
        if let Some(folder) = m.setting("music_folder") {
            let trimmed = folder.trim();
            if !trimmed.is_empty() {
                st.music_folder = trimmed.to_string();
            }
        }
        if let Some(v) = m.setting_u64("volume") {
            st.volume = v.min(100) as u8;
        }
        if let Some(ms) = m.setting_u64("fade_out_ms") {
            st.fade_out_ms = ms.clamp(0, 15_000);
        }
        if let Some(b) = m.setting_bool("shuffle") {
            st.shuffle = b;
        }
        if let Some(b) = m.setting_bool("heat_tiers") {
            st.heat_tiers = b;
        }
        if let Some(b) = m.setting_bool("toasts") {
            st.toasts = b;
        }
    }

    // In-game menu (default F10, rebindable via `[keys] menu`).
    m.menu(
        Key::F10,
        ChaseMenu {
            state: Rc::clone(&state),
        },
    );

    // Optional unbound hotkeys players can bind in VIper's Key Bindings tab.
    {
        let st = Rc::clone(&state);
        m.unbound_action("toggle_chase_ost", move |g| {
            let mut s = st.borrow_mut();
            s.enabled = !s.enabled;
            if !s.enabled {
                s.begin_fade_out(g.now_ms());
            }
            s.save_settings(g);
            let on = s.enabled;
            drop(s);
            let _ = g.notify(if on {
                "Police Chase OST: ON"
            } else {
                "Police Chase OST: OFF"
            });
            Ok(())
        });
    }
    {
        let st = Rc::clone(&state);
        m.unbound_action("next_track", move |g| {
            let mut s = st.borrow_mut();
            let manual = matches!(
                s.phase,
                PlaybackPhase::Playing {
                    manual_test: true,
                    ..
                }
            );
            let tier = if manual {
                HeatTier::General
            } else {
                HeatTier::from_wanted(s.last_wanted)
            };
            let test_mode = manual || s.last_wanted == 0;
            s.play_next(g, tier, test_mode);
            Ok(())
        });
    }
    {
        let st = Rc::clone(&state);
        m.unbound_action("volume_up", move |g| {
            let mut s = st.borrow_mut();
            let next = s.volume.saturating_add(10).min(100);
            s.set_volume(g, next);
            drop(s);
            let _ = g.notify(&format!("Chase OST Volume: {next}%"));
            Ok(())
        });
    }
    {
        let st = Rc::clone(&state);
        m.unbound_action("volume_down", move |g| {
            let mut s = st.borrow_mut();
            let next = s.volume.saturating_sub(10);
            s.set_volume(g, next);
            drop(s);
            let _ = g.notify(&format!("Chase OST Volume: {next}%"));
            Ok(())
        });
    }
    {
        let st = Rc::clone(&state);
        m.unbound_action("reload_folder", move |g| {
            let (count, dir) = {
                let mut s = st.borrow_mut();
                let count = s.reload_library();
                (count, s.library.display_dir.clone())
            };
            let _ = g.notify(&format!("Police Chase OST: {count} track(s) in {dir}"));
            Ok(())
        });
    }

    // Start polling wanted level & fading audio once the player is in the world.
    {
        let st = Rc::clone(&state);
        m.on_start(move |g| {
            {
                let mut s = st.borrow_mut();
                s.seed_rng(g.now_ms());
                s.load_settings(g);
                s.reload_library();
            }
            let tick_st = Rc::clone(&st);
            g.every(TICK_MS, move |g| {
                tick_st.borrow_mut().tick(g);
                Ok(Flow::Continue)
            });
            Ok(())
        });
    }

    // Cleanly stop audio and shut down the dedicated MCI worker thread on hot-reload unload.
    {
        let st = Rc::clone(&state);
        m.on_unload(move |_g| {
            st.borrow_mut().stop_immediately();
            mci_shutdown();
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum AudioEvent {
        StopAndClose,
        Play(String, u8),
        SetVolume(u8),
    }

    struct MockAudio {
        events: Vec<AudioEvent>,
        active_tracks: Vec<String>,
        max_concurrent_tracks: usize,
    }

    impl MockAudio {
        fn new() -> Self {
            Self {
                events: Vec::new(),
                active_tracks: Vec::new(),
                max_concurrent_tracks: 0,
            }
        }
    }

    impl AudioOps for MockAudio {
        fn is_available(&self) -> bool {
            true
        }

        fn play(&mut self, path: &str, volume_pct: u8) -> core::result::Result<(), u32> {
            self.events.push(AudioEvent::Play(path.to_string(), volume_pct));
            self.active_tracks.push(path.to_string());
            if self.active_tracks.len() > self.max_concurrent_tracks {
                self.max_concurrent_tracks = self.active_tracks.len();
            }
            Ok(())
        }

        fn stop_and_close(&mut self) {
            self.events.push(AudioEvent::StopAndClose);
            self.active_tracks.clear();
        }

        fn set_volume(&mut self, volume_pct: u8) -> core::result::Result<(), u32> {
            self.events.push(AudioEvent::SetVolume(volume_pct));
            Ok(())
        }

        fn is_playing(&mut self) -> bool {
            !self.active_tracks.is_empty()
        }
    }

    fn make_track(name: &str) -> Track {
        Track {
            path: format!("C:\\Music\\{name}.mp3"),
            title: name.to_string(),
        }
    }

    fn make_tiered_state() -> State {
        let mut st = State::new();
        st.shuffle = false;
        st.heat_tiers = true;
        st.fade_out_ms = 500;
        let low = vec![make_track("low_1"), make_track("low_2")];
        let mid = vec![make_track("mid_1"), make_track("mid_2")];
        let high = vec![make_track("high_1"), make_track("high_2")];
        let mut all = Vec::new();
        all.extend(low.clone());
        all.extend(mid.clone());
        all.extend(high.clone());
        st.library = TrackLibrary {
            resolved_dir: "C:\\Music".to_string(),
            display_dir: "C:\\Music".to_string(),
            general: Vec::new(),
            low,
            mid,
            high,
            all,
        };
        st
    }

    fn assert_every_play_preceded_by_stop(events: &[AudioEvent]) {
        for (i, ev) in events.iter().enumerate() {
            if matches!(ev, AudioEvent::Play(_, _)) {
                assert!(
                    i > 0 && matches!(events[i - 1], AudioEvent::StopAndClose),
                    "Play at index {i} was not immediately preceded by StopAndClose: {events:?}"
                );
            }
        }
    }

    #[test]
    fn version_matches_cargo_toml() {
        assert_eq!(VERSION, "0.1.2");
    }

    #[test]
    fn relative_path_with_leading_slash_resolves_cleanly() {
        let mut st = State::new();
        st.music_folder = "/mods/viper-police-chase-ost/tracks/".to_string();
        let (resolved, _) = st.resolve_folder_path();
        assert_eq!(resolved, DEFAULT_FOLDER);
    }

    #[test]
    fn tier_transitions_up_always_stop_before_play_and_never_overlap() {
        let mut st = make_tiered_state();
        let mut audio = MockAudio::new();
        let mut noop = |_: &str| {};

        st.tick_with(100, 1, &mut audio, &mut noop); // Idle -> Low
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("low_"));

        st.tick_with(200, 2, &mut audio, &mut noop); // Same tier (Low) -> no restart
        let plays_after_low = audio
            .events
            .iter()
            .filter(|e| matches!(e, AudioEvent::Play(_, _)))
            .count();
        assert_eq!(plays_after_low, 1);

        st.tick_with(300, 3, &mut audio, &mut noop); // Low -> Mid
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("mid_"));

        st.tick_with(400, 5, &mut audio, &mut noop); // Mid -> High
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("high_"));

        assert_eq!(audio.max_concurrent_tracks, 1);
        assert_every_play_preceded_by_stop(&audio.events);
    }

    #[test]
    fn tier_transitions_down_and_escape_to_zero_stop_cleanly() {
        let mut st = make_tiered_state();
        let mut audio = MockAudio::new();
        let mut noop = |_: &str| {};

        st.tick_with(100, 5, &mut audio, &mut noop); // High
        assert!(audio.active_tracks[0].contains("high_"));

        st.tick_with(200, 3, &mut audio, &mut noop); // High -> Mid
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("mid_"));

        st.tick_with(300, 1, &mut audio, &mut noop); // Mid -> Low
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("low_"));

        // Wanted drops to 0 -> begins fade out (500ms)
        st.tick_with(400, 0, &mut audio, &mut noop);
        assert!(matches!(st.phase, PlaybackPhase::FadingOut { .. }));

        // Mid-fade
        st.tick_with(650, 0, &mut audio, &mut noop);
        assert!(matches!(st.phase, PlaybackPhase::FadingOut { .. }));

        // Fade completes -> stop & close, Idle, 0 active tracks
        st.tick_with(950, 0, &mut audio, &mut noop);
        assert_eq!(st.phase, PlaybackPhase::Idle);
        assert!(st.current_track.is_none());
        assert_eq!(audio.active_tracks.len(), 0);
        assert_eq!(audio.max_concurrent_tracks, 1);
        assert_every_play_preceded_by_stop(&audio.events);
    }

    #[test]
    fn rapid_wanted_oscillation_never_allows_multiple_active_tracks() {
        let mut st = make_tiered_state();
        st.fade_out_ms = 0; // Immediate stop on 0
        let mut audio = MockAudio::new();
        let mut noop = |_: &str| {};

        let sequence = [1, 3, 5, 2, 4, 1, 3, 6, 2, 0, 4, 1, 5, 0];
        for (idx, &stars) in sequence.iter().enumerate() {
            let now = ((idx + 1) as u64) * 100;
            st.tick_with(now, stars, &mut audio, &mut noop);
            assert!(
                audio.active_tracks.len() <= 1,
                "Multiple active tracks at step {idx} (stars={stars}): {:?}",
                audio.active_tracks
            );
        }

        assert_eq!(audio.max_concurrent_tracks, 1);
        assert_eq!(audio.active_tracks.len(), 0);
        assert_eq!(st.phase, PlaybackPhase::Idle);
        assert_every_play_preceded_by_stop(&audio.events);
    }

    #[test]
    fn mid_fade_resume_switches_tier_cleanly_or_restores_same_tier() {
        let mut st = make_tiered_state();
        let mut audio = MockAudio::new();
        let mut noop = |_: &str| {};

        // Start at Mid (3*), then escape -> fading out
        st.tick_with(100, 3, &mut audio, &mut noop);
        let initial_track = audio.active_tracks[0].clone();
        st.tick_with(200, 0, &mut audio, &mut noop);
        assert!(matches!(st.phase, PlaybackPhase::FadingOut { .. }));

        // Regain same tier (3*) mid-fade -> resumes without restarting
        st.tick_with(300, 3, &mut audio, &mut noop);
        assert!(matches!(st.phase, PlaybackPhase::Playing { tier: HeatTier::Mid, .. }));
        assert_eq!(audio.active_tracks.len(), 1);
        assert_eq!(audio.active_tracks[0], initial_track);

        // Escape again, then regain High (5*) mid-fade -> stops old & plays High
        st.tick_with(400, 0, &mut audio, &mut noop);
        st.tick_with(500, 5, &mut audio, &mut noop);
        assert!(matches!(st.phase, PlaybackPhase::Playing { tier: HeatTier::High, .. }));
        assert_eq!(audio.active_tracks.len(), 1);
        assert!(audio.active_tracks[0].contains("high_"));
        assert_eq!(audio.max_concurrent_tracks, 1);
        assert_every_play_preceded_by_stop(&audio.events);
    }

    #[test]
    fn unload_stop_immediately_clears_active_track() {
        let mut st = make_tiered_state();
        let mut audio = MockAudio::new();
        let mut noop = |_: &str| {};

        st.tick_with(100, 4, &mut audio, &mut noop);
        assert_eq!(audio.active_tracks.len(), 1);

        st.stop_immediately_with(&mut audio);
        assert_eq!(audio.active_tracks.len(), 0);
        assert_eq!(st.phase, PlaybackPhase::Idle);
        assert!(st.current_track.is_none());
    }
}
