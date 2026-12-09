//! Better Snapmatic (`viper_better_snapmatic` v0.1.0) — GTA VI Snapmatic Photos, Reels,
//! Protagonist Profiles & Contact Reactions for VIper.
//!
//! ## Features
//! - **Snap Photo & Post (`snap_photo`, default `Alt+K`)**:
//!   Captures the live GTA VI game window via zero-import PEB-resolved `user32.dll` + `gdi32.dll`
//!   into a standard 24-bit `.bmp` under `<game>\mods\viper-snapmatic\media\snap_<id>.bmp`
//!   (gracefully creating a metadata-only post if capture is unavailable), detects the active
//!   protagonist (`@jason_duval` vs `@lucia_caminos`), records coordinates/heading/in-game clock,
//!   plays camera confirm audio, and posts to their Snapmatic profile.
//! - **Record Video / Reel (`record_reel`, default `Alt+R`)**:
//!   Captures frames every 400ms up to configurable max length (`4s` / `6s` / `10s`, default `4s`)
//!   into `media\reel_<id>_00.bmp..NN.bmp` with a live `REC 00:0X` indicator, then publishes the
//!   Reel automatically when stopped or when max duration is reached.
//! - **Send Posts & Reels to Contacts**:
//!   Send your latest post (or any post from a profile) to Lucia, Jason, Cal Hampton, Boobie Ike,
//!   Dre'Quan, Brian Heder, or Raul Bautista (plus an `Auto-Send New Posts to Partner` toggle).
//!   Contacts reply with a realistic `2.5s-5s` delayed `<3` reaction chime, HUD toast, and
//!   persisted reaction on the post.
//! - **In-Game Profile Browser + Auto-Generated Dark-Mode HTML Gallery**:
//!   Browse `@jason_duval` and `@lucia_caminos` profiles directly in the `Better Snapmatic v0.1.0`
//!   mod menu, and view actual `.bmp` photos and playable frame-looping `.bmp` Reels in
//!   `<game>\mods\viper-snapmatic\gallery.html` alongside `feed.json`.

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod capture;
mod feed;
mod gallery;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use capture::{
    capture_window_bmp, delete_path, ensure_dir_all, join_path, read_bytes, resolve_game_dir,
    write_bytes, PHOTO_MAX_WIDTH, REEL_MAX_WIDTH,
};
use feed::{
    generate_caption, initial_likes, CaptionStyle, PostKind, ProfileId, ReactionQueue,
    SnapmaticFeed, SnapmaticPost, CONTACTS, DEFAULT_REEL_DURATION_IDX, REEL_DURATIONS_SECS,
    REEL_FRAME_INTERVAL_MS,
};
use gallery::render_gallery_html;
use viper::audio;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Chord, Flow, Game, Key, Mod, Result};
use viper_rt::config::Config;
#[cfg(not(test))]
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.1.0";

/// Default hotkeys seeded into `mods/viper_better_snapmatic.toml` under `[keys]`.
const DEFAULT_KEY_SNAP_PHOTO: &str = "Alt+K";
const DEFAULT_KEY_RECORD_REEL: &str = "Alt+R";

/// Relative data folders under `<game_dir>`.
const SNAPMATIC_DIR_REL: &str = "mods\\viper-snapmatic";
const SNAPMATIC_MEDIA_REL: &str = "mods\\viper-snapmatic\\media";

/// Verified GTA VI 1.0.2.1 HUD frontend sound set & cue hashes.
const MENU_SOUNDS: u32 = 0xC39B_8368;
const SOUND_OK: u32 = 0x2290_93E8;
const SOUND_NO: u32 = 0x9437_2832;

/// Background tick cadence (ms) for Reel frame capture & delayed contact reactions.
const TICK_INTERVAL_MS: u64 = 200;
/// Maximum `feed.json` read size (4 MiB).
const MAX_FEED_JSON_BYTES: usize = 4 * 1024 * 1024;

// Store keys (`g.store()`).
const KEY_AUTO_SEND_PARTNER: &str = "snapmatic.auto_send_partner";
const KEY_REEL_DURATION_IDX: &str = "snapmatic.reel_duration_idx";
const KEY_CAPTION_STYLE_IDX: &str = "snapmatic.caption_style_idx";
const KEY_SAVE_GALLERY_HTML: &str = "snapmatic.save_gallery_html";

// Menu page IDs.
const PAGE_MAIN: u32 = 0;
const PAGE_SEND_CONTACT: u32 = 1;
const PAGE_PROFILE_JASON: u32 = 2;
const PAGE_PROFILE_LUCIA: u32 = 3;
const PAGE_POST_DETAIL: u32 = 4;

// Main page row indices.
const ROW_SNAP_PHOTO: usize = 0;
const ROW_RECORD_REEL: usize = 1;
const ROW_SEND_LATEST: usize = 2;
const ROW_BROWSE_JASON: usize = 3;
const ROW_BROWSE_LUCIA: usize = 4;
const ROW_AUTO_SEND: usize = 5;
const ROW_REEL_LENGTH: usize = 6;
const ROW_CAPTION_STYLE: usize = 7;
const ROW_SAVE_GALLERY: usize = 8;

// ---------------------------------------------------------------------------
// VIper Launcher Key Bindings TOML seeding (`mods/viper_better_snapmatic.toml`)
// ---------------------------------------------------------------------------

/// Seeds missing `[keys]` entries (`snap_photo = "Alt+K"`, `record_reel = "Alt+R"`)
/// into `mods/viper_better_snapmatic.toml` so VIper Launcher's Key Bindings tab displays
/// and lets players rebind them alongside `menu`. Never overwrites existing user bindings.
fn seed_missing_keybindings_toml(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;
    if cfg.get("keys.snap_photo").is_none() {
        cfg.set("keys.snap_photo", DEFAULT_KEY_SNAP_PHOTO);
        changed = true;
    }
    if cfg.get("keys.record_reel").is_none() {
        cfg.set("keys.record_reel", DEFAULT_KEY_RECORD_REEL);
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
    let toml_path = sys::WidePath::join(&[base_dir], "mods\\viper_better_snapmatic.toml");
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
        let parent_dll = sys::WidePath::join(&[&parent], "mods\\viper_better_snapmatic.dll");
        if sys::file_attributes(&parent_dll).is_some() {
            seed_keybindings_in_dir(&parent);
        }
    }
}

// ---------------------------------------------------------------------------
// Active Reel Recording Session & Runtime State
// ---------------------------------------------------------------------------

struct ActiveReel {
    post_id: u64,
    profile: ProfileId,
    started_ms: u64,
    last_frame_ms: u64,
    max_duration_ms: u64,
    frames: Vec<String>,
    clock: String,
    hour: u32,
    x: f32,
    y: f32,
    z: f32,
    heading: f32,
}

struct SnapmaticState {
    // Persisted settings
    auto_send_partner: bool,
    reel_duration_idx: usize,
    caption_style: CaptionStyle,
    save_gallery_html: bool,

    // Runtime paths & feed
    game_dir: Option<String>,
    feed: SnapmaticFeed,
    reactions: ReactionQueue,
    recording: Option<ActiveReel>,

    // Menu navigation selection
    selected_post_id: Option<u64>,
    profile_list_ids: Vec<u64>,
    active_profile_page: ProfileId,
}

impl Default for SnapmaticState {
    fn default() -> Self {
        Self {
            auto_send_partner: false,
            reel_duration_idx: DEFAULT_REEL_DURATION_IDX,
            caption_style: CaptionStyle::AutoLocation,
            save_gallery_html: true,
            game_dir: None,
            feed: SnapmaticFeed::default(),
            reactions: ReactionQueue::default(),
            recording: None,
            selected_post_id: None,
            profile_list_ids: Vec::new(),
            active_profile_page: ProfileId::Jason,
        }
    }
}

impl SnapmaticState {
    fn reel_max_secs(&self) -> u32 {
        REEL_DURATIONS_SECS[self.reel_duration_idx.min(REEL_DURATIONS_SECS.len() - 1)]
    }

    fn cycle_reel_duration(&mut self) {
        self.reel_duration_idx = (self.reel_duration_idx + 1) % REEL_DURATIONS_SECS.len();
    }

    fn snapmatic_dir(&self) -> Option<String> {
        self.game_dir
            .as_deref()
            .map(|d| join_path(d, SNAPMATIC_DIR_REL))
    }

    fn media_dir(&self) -> Option<String> {
        self.game_dir
            .as_deref()
            .map(|d| join_path(d, SNAPMATIC_MEDIA_REL))
    }

    fn ensure_dirs(&self) -> bool {
        let Some(base) = self.snapmatic_dir() else {
            return false;
        };
        let Some(media) = self.media_dir() else {
            return false;
        };
        ensure_dir_all(&base) && ensure_dir_all(&media)
    }

    fn load_store(&mut self, g: &Game<'_>) {
        let s = g.store();
        if let Some(v) = s.get_bool(KEY_AUTO_SEND_PARTNER) {
            self.auto_send_partner = v;
        }
        if let Some(v) = s.get_i64(KEY_REEL_DURATION_IDX) {
            let idx = (v.max(0) as usize).min(REEL_DURATIONS_SECS.len() - 1);
            self.reel_duration_idx = idx;
        }
        if let Some(v) = s.get_i64(KEY_CAPTION_STYLE_IDX) {
            self.caption_style = CaptionStyle::from_index(v.max(0) as usize);
        }
        if let Some(v) = s.get_bool(KEY_SAVE_GALLERY_HTML) {
            self.save_gallery_html = v;
        }
    }

    fn save_store(&self, g: &Game<'_>) {
        let s = g.store();
        let _ = s.set(KEY_AUTO_SEND_PARTNER, self.auto_send_partner);
        let _ = s.set(KEY_REEL_DURATION_IDX, self.reel_duration_idx as i64);
        let _ = s.set(KEY_CAPTION_STYLE_IDX, self.caption_style.index() as i64);
        let _ = s.set(KEY_SAVE_GALLERY_HTML, self.save_gallery_html);
    }

    fn load_feed_from_disk(&mut self) {
        let Some(dir) = self.snapmatic_dir() else {
            return;
        };
        let path = join_path(&dir, "feed.json");
        if let Some(bytes) = read_bytes(&path, MAX_FEED_JSON_BYTES) {
            if let Ok(text) = String::from_utf8(bytes) {
                if let Some(parsed) = SnapmaticFeed::from_json(&text) {
                    self.feed = parsed;
                }
            }
        }
    }

    fn persist_feed_and_gallery(&self) {
        if !self.ensure_dirs() {
            return;
        }
        let Some(dir) = self.snapmatic_dir() else {
            return;
        };
        let json = self.feed.to_json();
        let feed_path = join_path(&dir, "feed.json");
        let _ = write_bytes(&feed_path, json.as_bytes());

        if self.save_gallery_html {
            let html = render_gallery_html(&self.feed);
            let gallery_path = join_path(&dir, "gallery.html");
            let _ = write_bytes(&gallery_path, html.as_bytes());
        }
    }

    fn detect_profile(&self, g: &Game<'_>) -> ProfileId {
        if let Ok(me) = g.player() {
            if let Ok(model) = me.model() {
                return ProfileId::from_model_hash(model.hash());
            }
        }
        ProfileId::LeonidaLocal
    }

    fn player_snapshot(&self, g: &Game<'_>) -> (ProfileId, f32, f32, f32, f32, String, u32) {
        let profile = self.detect_profile(g);
        let (x, y, z, heading) = g
            .player()
            .ok()
            .map(|me| {
                let p = me.position().unwrap_or_default();
                let h = me.heading().unwrap_or(0.0);
                (p.x, p.y, p.z, h)
            })
            .unwrap_or((0.0, 0.0, 0.0, 0.0));
        let (hour, min, _) = g.clock_time();
        let clock = format!("{:02}:{:02}", hour % 24, min % 60);
        (profile, x, y, z, heading, clock, hour % 24)
    }

    /// Captures a single photo and posts it immediately to the active protagonist's Snapmatic profile.
    fn snap_photo(&mut self, g: &Game<'_>) {
        let now_ms = g.now_ms();
        let (profile, x, y, z, heading, clock, hour) = self.player_snapshot(g);
        let post_id = self.feed.alloc_id();

        let mut media_files = Vec::new();
        if self.ensure_dirs() {
            if let Some(bmp) = capture_window_bmp(PHOTO_MAX_WIDTH) {
                if let Some(media_dir) = self.media_dir() {
                    let fname = format!("snap_{post_id}.bmp");
                    let full = join_path(&media_dir, &fname);
                    if write_bytes(&full, &bmp) {
                        media_files.push(format!("media/{fname}"));
                    }
                }
            }
        }

        let caption = generate_caption(
            self.caption_style,
            profile,
            PostKind::Photo,
            x,
            y,
            hour,
            post_id,
        );
        let likes = initial_likes(post_id, PostKind::Photo, now_ms);
        let post = SnapmaticPost {
            id: post_id,
            profile,
            kind: PostKind::Photo,
            media_files,
            caption,
            clock,
            x,
            y,
            z,
            heading,
            likes,
            reactions: Vec::new(),
        };
        self.feed.add_post(post);
        self.persist_feed_and_gallery();

        play_sound(g, true);
        let _ = g.notify(&format!(
            "Posted to {}'s Snapmatic! ({likes} likes)",
            profile.handle()
        ));

        if self.auto_send_partner {
            let partner = profile.partner_contact();
            let _ = self.reactions.schedule(&self.feed, post_id, partner, now_ms);
        }
    }

    /// Toggles Reel recording on/off.
    fn toggle_reel(&mut self, g: &Game<'_>) {
        if self.recording.is_some() {
            self.finish_reel(g);
            return;
        }

        let now_ms = g.now_ms();
        let (profile, x, y, z, heading, clock, hour) = self.player_snapshot(g);
        let post_id = self.feed.alloc_id();
        let max_secs = self.reel_max_secs();
        let max_duration_ms = (max_secs as u64) * 1_000;

        let mut reel = ActiveReel {
            post_id,
            profile,
            started_ms: now_ms,
            last_frame_ms: now_ms,
            max_duration_ms,
            frames: Vec::new(),
            clock,
            hour,
            x,
            y,
            z,
            heading,
        };

        self.capture_reel_frame(&mut reel);
        self.recording = Some(reel);

        play_sound(g, true);
        let _ = g.help_text(&format!("Snapmatic REC 00:00 (max {max_secs}s)"), 1_200);
    }

    fn capture_reel_frame(&self, reel: &mut ActiveReel) {
        if !self.ensure_dirs() {
            return;
        }
        let Some(media_dir) = self.media_dir() else {
            return;
        };
        if let Some(bmp) = capture_window_bmp(REEL_MAX_WIDTH) {
            let frame_idx = reel.frames.len();
            let fname = format!("reel_{}_{:02}.bmp", reel.post_id, frame_idx);
            let full = join_path(&media_dir, &fname);
            if write_bytes(&full, &bmp) {
                reel.frames.push(format!("media/{fname}"));
            }
        }
    }

    fn finish_reel(&mut self, g: &Game<'_>) {
        let Some(reel) = self.recording.take() else {
            return;
        };
        let now_ms = g.now_ms();
        let _ = g.clear_help_text();

        let caption = generate_caption(
            self.caption_style,
            reel.profile,
            PostKind::Reel,
            reel.x,
            reel.y,
            reel.hour,
            reel.post_id,
        );
        let likes = initial_likes(reel.post_id, PostKind::Reel, now_ms);
        let frame_count = reel.frames.len();
        let post = SnapmaticPost {
            id: reel.post_id,
            profile: reel.profile,
            kind: PostKind::Reel,
            media_files: reel.frames,
            caption,
            clock: reel.clock,
            x: reel.x,
            y: reel.y,
            z: reel.z,
            heading: reel.heading,
            likes,
            reactions: Vec::new(),
        };
        let post_id = post.id;
        let profile = post.profile;
        self.feed.add_post(post);
        self.persist_feed_and_gallery();

        play_sound(g, true);
        let _ = g.notify(&format!(
            "Posted Reel ({frame_count}f) to {}'s Snapmatic! ({likes} likes)",
            profile.handle()
        ));

        if self.auto_send_partner {
            let partner = profile.partner_contact();
            let _ = self.reactions.schedule(&self.feed, post_id, partner, now_ms);
        }
    }

    fn send_post_to_contact(&mut self, g: &Game<'_>, post_id: u64, contact: &str) {
        let now_ms = g.now_ms();
        match self.reactions.schedule(&self.feed, post_id, contact, now_ms) {
            Some(_) => {
                play_sound(g, true);
                let _ = g.notify(&format!("Sent Snapmatic #{post_id} to {contact}!"));
            }
            None => {
                play_sound(g, false);
                if let Some(post) = self.feed.find_post(post_id) {
                    if post.has_reaction_from(contact) {
                        let _ = g.notify(&format!("{contact} already reacted to #{post_id}."));
                    } else {
                        let _ = g.notify(&format!("Already sent #{post_id} to {contact}."));
                    }
                } else {
                    let _ = g.notify("No Snapmatic post selected.");
                }
            }
        }
    }

    fn delete_post(&mut self, g: &Game<'_>, post_id: u64) -> bool {
        let Some(removed) = self.feed.delete_post(post_id) else {
            return false;
        };
        self.reactions.purge_post(post_id);

        if let Some(dir) = self.snapmatic_dir() {
            for rel in &removed.media_files {
                let win_rel = rel.replace('/', "\\");
                let full = join_path(&dir, &win_rel);
                let _ = delete_path(&full);
            }
        }
        self.persist_feed_and_gallery();
        play_sound(g, true);
        let _ = g.notify(&format!("Deleted Snapmatic #{post_id}."));
        true
    }

    /// Periodic 200ms tick: captures Reel frames & delivers due contact reactions.
    fn tick(&mut self, g: &Game<'_>) {
        let now_ms = g.now_ms();

        // 1. Active Reel frame capture & auto-stop at max duration
        let mut should_finish = false;
        if let Some(mut reel) = self.recording.take() {
            let elapsed = now_ms.saturating_sub(reel.started_ms);
            if elapsed >= reel.max_duration_ms {
                self.recording = Some(reel);
                should_finish = true;
            } else {
                if now_ms.saturating_sub(reel.last_frame_ms) >= REEL_FRAME_INTERVAL_MS {
                    reel.last_frame_ms = now_ms;
                    self.capture_reel_frame(&mut reel);
                    let secs = (elapsed / 1_000) as u32;
                    let _ = g.help_text(
                        &format!("Snapmatic REC 00:{secs:02} ({} frames)", reel.frames.len()),
                        1_200,
                    );
                }
                self.recording = Some(reel);
            }
        }
        if should_finish {
            self.finish_reel(g);
        }

        // 2. Deliver due delayed contact reactions
        let delivered = self.reactions.process_due(&mut self.feed, now_ms);
        if !delivered.is_empty() {
            self.persist_feed_and_gallery();
            for rx in delivered {
                play_sound(g, true);
                let _ = g.notify(&rx.toast_text());
            }
        }
    }

    fn shutdown(&mut self, g: &Game<'_>) {
        if self.recording.is_some() {
            self.finish_reel(g);
        }
        let _ = g.clear_help_text();
        self.persist_feed_and_gallery();
    }
}

fn play_sound(g: &Game<'_>, ok: bool) {
    let cue = if ok { SOUND_OK } else { SOUND_NO };
    let _ = audio::play_frontend(g, MENU_SOUNDS, cue);
}

fn refresh_rows(menu: &mut Menu, page: Page) {
    if let Some(cur) = menu.page_mut() {
        cur.set_rows(page.rows);
    }
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

fn register(m: &mut Mod) {
    m.author("VIper Community");

    let shared = Rc::new(RefCell::new(SnapmaticState::default()));

    // Standardized Mod Menu (auto-assigned a free F5-F12 key by VIper Launcher).
    m.mod_menu(SnapmaticMenu {
        shared: shared.clone(),
    });

    // Snap Photo & Post (`Alt+K`, auto-seeded into `mods/viper_better_snapmatic.toml`).
    {
        let s = shared.clone();
        m.action("snap_photo", Chord::new(Key::K).alt(), move |g| {
            s.borrow_mut().snap_photo(g);
            Ok(())
        });
    }

    // Start / Stop Reel Recording (`Alt+R`, auto-seeded into `mods/viper_better_snapmatic.toml`).
    {
        let s = shared.clone();
        m.action("record_reel", Chord::new(Key::R).alt(), move |g| {
            s.borrow_mut().toggle_reel(g);
            Ok(())
        });
    }

    // Initialize on world entry.
    {
        let s = shared.clone();
        m.on_start(move |g| {
            #[cfg(not(test))]
            ensure_launcher_keybindings_seeded();

            {
                let mut st = s.borrow_mut();
                st.game_dir = resolve_game_dir();
                st.load_store(g);
                st.load_feed_from_disk();
                if st.save_gallery_html {
                    st.persist_feed_and_gallery();
                }
                viper::log!(
                    "better-snapmatic v{MOD_VERSION}: started (posts={}, auto_send={}, reel={}s, gallery={})",
                    st.feed.posts.len(),
                    st.auto_send_partner,
                    st.reel_max_secs(),
                    st.save_gallery_html,
                );
            }

            let s_tick = s.clone();
            g.every(TICK_INTERVAL_MS, move |g| {
                s_tick.borrow_mut().tick(g);
                Ok(Flow::Continue)
            });
            Ok(())
        });
    }

    // Cleanly finalize recording & persist feed on hot-reload / unload.
    {
        let s = shared.clone();
        m.on_unload(move |g| {
            s.borrow_mut().shutdown(g);
            viper::log!("better-snapmatic v{MOD_VERSION}: unloaded cleanly");
            Ok(())
        });
    }
}

// ---------------------------------------------------------------------------
// Standardized Mod Menu (`Better Snapmatic v0.1.0`)
// ---------------------------------------------------------------------------

struct SnapmaticMenu {
    shared: Rc<RefCell<SnapmaticState>>,
}

impl SnapmaticMenu {
    fn main_page(&self, g: &Game<'_>) -> Page {
        let st = self.shared.borrow();
        let active = st.detect_profile(g);
        let jason_stats = st.feed.stats_for_profile(ProfileId::Jason);
        let lucia_stats = st.feed.stats_for_profile(ProfileId::Lucia);
        let latest_detail = st
            .feed
            .latest_post()
            .map(|p| format!("#{} {}", p.id, p.kind.label()))
            .unwrap_or_else(|| String::from("None"));

        let (reel_label, reel_detail) = if let Some(ref rec) = st.recording {
            let secs = g.now_ms().saturating_sub(rec.started_ms) / 1_000;
            (
                format!("Stop Reel Recording ({DEFAULT_KEY_RECORD_REEL})"),
                format!("REC 00:{secs:02}"),
            )
        } else {
            (
                format!("Start Reel Recording ({DEFAULT_KEY_RECORD_REEL})"),
                format!("Max {}s", st.reel_max_secs()),
            )
        };

        Page::new(
            PAGE_MAIN,
            format!("Better Snapmatic v{MOD_VERSION}"),
            vec![
                Row::action(format!("Snap & Post Photo ({DEFAULT_KEY_SNAP_PHOTO})"))
                    .detail(active.handle())
                    .description("Capture a live screenshot and post it to your active protagonist's Snapmatic profile."),
                Row::action(reel_label)
                    .detail(reel_detail)
                    .description("Record a short multi-frame Snapmatic Reel and publish it automatically."),
                Row::submenu("Send Latest Post to Contact")
                    .detail(latest_detail)
                    .description("Send your latest Snapmatic Photo or Reel to a contact for a delayed <3 reaction."),
                Row::submenu("Browse @jason_duval Profile")
                    .detail(format!("{} posts", jason_stats.total_posts()))
                    .description("View Jason's Snapmatic photos, reels, likes, and contact reactions."),
                Row::submenu("Browse @lucia_caminos Profile")
                    .detail(format!("{} posts", lucia_stats.total_posts()))
                    .description("View Lucia's Snapmatic photos, reels, likes, and contact reactions."),
                Row::toggle("Auto-Send New Posts to Partner", st.auto_send_partner)
                    .description("Automatically send every new Snapmatic post or Reel to Lucia/Jason."),
                Row::action("Reel Max Length")
                    .detail(format!("{}s", st.reel_max_secs()))
                    .description("Cycle maximum Reel recording duration (4s / 6s / 10s)."),
                Row::action("Caption Style")
                    .detail(st.caption_style.label())
                    .description("Cycle automatic caption preset (Auto Location / Vice Vibes / Bonnie & Clyde / Minimal)."),
                Row::toggle("Save Gallery HTML", st.save_gallery_html)
                    .description("Keep mods\\viper-snapmatic\\gallery.html updated for viewing photos & Reels in a browser."),
            ],
        )
    }

    fn send_contact_page(&self) -> Page {
        let st = self.shared.borrow();
        let target_id = st
            .selected_post_id
            .or_else(|| st.feed.latest_post().map(|p| p.id));

        let mut rows = Vec::new();
        let Some(post_id) = target_id.filter(|&id| st.feed.find_post(id).is_some()) else {
            rows.push(
                Row::action("No Snapmatic posts yet")
                    .description("Press Alt+K to snap a photo or Alt+R to record a Reel first."),
            );
            return Page::new(PAGE_SEND_CONTACT, "Send to Contact", rows);
        };

        let post = st.feed.find_post(post_id);
        for &contact in CONTACTS {
            let already_reacted = post.is_some_and(|p| p.has_reaction_from(contact));
            let pending = st
                .reactions
                .pending
                .iter()
                .any(|r| r.post_id == post_id && r.contact.eq_ignore_ascii_case(contact));
            let detail = if already_reacted {
                "Reacted <3"
            } else if pending {
                "Sending..."
            } else {
                "Send"
            };
            rows.push(
                Row::action(contact)
                    .detail(detail)
                    .description(format!("Send Snapmatic #{post_id} to {contact}.")),
            );
        }

        Page::new(
            PAGE_SEND_CONTACT,
            format!("Send Post #{post_id} to Contact"),
            rows,
        )
    }

    fn profile_page(&self, profile: ProfileId) -> Page {
        let mut st = self.shared.borrow_mut();
        st.active_profile_page = profile;
        let stats = st.feed.stats_for_profile(profile);
        let posts: Vec<SnapmaticPost> = st
            .feed
            .posts_for_profile(profile)
            .into_iter()
            .cloned()
            .collect();
        st.profile_list_ids = posts.iter().map(|p| p.id).collect();

        let mut rows = Vec::with_capacity(posts.len() + 2);
        rows.push(
            Row::action(format!(
                "{} | {}P {}R | {} Likes",
                profile.handle(),
                stats.photo_count,
                stats.reel_count,
                stats.total_likes
            ))
            .detail(format!("{} <3", stats.total_reactions))
            .description(profile.bio()),
        );

        if posts.is_empty() {
            rows.push(
                Row::action("No posts on this profile yet")
                    .description("Switch to this protagonist and press Alt+K or Alt+R to post."),
            );
        } else {
            for p in &posts {
                let tag = match p.kind {
                    PostKind::Photo => "Photo",
                    PostKind::Reel => "Reel",
                };
                let label = format!("[{tag}] {}", p.caption);
                let detail = if p.reactions.is_empty() {
                    format!("{} | {} likes", p.clock, p.likes)
                } else {
                    format!("{} | {}L {}<3", p.clock, p.likes, p.reactions.len())
                };
                rows.push(
                    Row::submenu(label)
                        .detail(detail)
                        .description(format!("Reactions: {}", p.reactions_summary())),
                );
            }
        }

        let page_id = match profile {
            ProfileId::Lucia => PAGE_PROFILE_LUCIA,
            _ => PAGE_PROFILE_JASON,
        };
        Page::new(page_id, format!("{}'s Profile", profile.handle()), rows)
    }

    fn post_detail_page(&self, post_id: u64) -> Page {
        let st = self.shared.borrow();
        let Some(post) = st.feed.find_post(post_id) else {
            return Page::new(
                PAGE_POST_DETAIL,
                "Post Not Found",
                vec![Row::action("This post was deleted.")],
            );
        };

        let media_info = if post.media_files.is_empty() {
            String::from("Metadata only")
        } else if post.kind == PostKind::Reel {
            format!("{} BMP frames", post.media_files.len())
        } else {
            String::from("BMP saved")
        };

        Page::new(
            PAGE_POST_DETAIL,
            format!("{} #{}", post.kind.label(), post.id),
            vec![
                Row::action(post.caption.clone())
                    .detail(format!("{} | {} likes", post.clock, post.likes))
                    .description(format!(
                        "{} | {} | Reactions: {}",
                        post.profile.handle(),
                        media_info,
                        post.reactions_summary()
                    )),
                Row::submenu("Send to Contact")
                    .detail(format!("{} <3", post.reactions.len()))
                    .description("Send this post to Lucia, Jason, or another contact."),
                Row::action("Delete Post")
                    .detail("Remove")
                    .description("Delete this post from the Snapmatic feed and remove its saved BMP file(s)."),
            ],
        )
    }
}

impl MenuHandler for SnapmaticMenu {
    fn open(&mut self, g: &Game<'_>) -> Result<Page> {
        Ok(self.main_page(g))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            // --- Main Page ---
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SNAP_PHOTO,
            } => {
                self.shared.borrow_mut().snap_photo(g);
                refresh_rows(menu, self.main_page(g));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_RECORD_REEL,
            } => {
                self.shared.borrow_mut().toggle_reel(g);
                refresh_rows(menu, self.main_page(g));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_SEND_LATEST,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.selected_post_id = st.feed.latest_post().map(|p| p.id);
                }
                menu.push(self.send_contact_page());
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_BROWSE_JASON,
            } => {
                menu.push(self.profile_page(ProfileId::Jason));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_BROWSE_LUCIA,
            } => {
                menu.push(self.profile_page(ProfileId::Lucia));
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_AUTO_SEND,
                on,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.auto_send_partner = on;
                    st.save_store(g);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page(g));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_REEL_LENGTH,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.cycle_reel_duration();
                    st.save_store(g);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page(g));
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_CAPTION_STYLE,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.caption_style = st.caption_style.next();
                    st.save_store(g);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page(g));
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_SAVE_GALLERY,
                on,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.save_gallery_html = on;
                    st.save_store(g);
                    if st.save_gallery_html {
                        st.persist_feed_and_gallery();
                    }
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page(g));
            }

            // --- Send to Contact Submenu ---
            Event::Selected {
                page: PAGE_SEND_CONTACT,
                row,
            } => {
                let target_id = {
                    let st = self.shared.borrow();
                    st.selected_post_id
                        .or_else(|| st.feed.latest_post().map(|p| p.id))
                };
                if let (Some(post_id), Some(&contact)) = (target_id, CONTACTS.get(row)) {
                    self.shared
                        .borrow_mut()
                        .send_post_to_contact(g, post_id, contact);
                    refresh_rows(menu, self.send_contact_page());
                } else {
                    play_sound(g, false);
                }
            }

            // --- Jason / Lucia Profile Submenus ---
            Event::Selected {
                page: PAGE_PROFILE_JASON | PAGE_PROFILE_LUCIA,
                row: 0,
            } => {
                let profile = self.shared.borrow().active_profile_page;
                let stats = self.shared.borrow().feed.stats_for_profile(profile);
                play_sound(g, true);
                let _ = g.notify(&format!(
                    "{}: {} photos, {} reels, {} likes",
                    profile.handle(),
                    stats.photo_count,
                    stats.reel_count,
                    stats.total_likes
                ));
            }
            Event::Selected {
                page: PAGE_PROFILE_JASON | PAGE_PROFILE_LUCIA,
                row,
            } if row >= 1 => {
                let post_id = self
                    .shared
                    .borrow()
                    .profile_list_ids
                    .get(row - 1)
                    .copied();
                if let Some(id) = post_id {
                    self.shared.borrow_mut().selected_post_id = Some(id);
                    menu.push(self.post_detail_page(id));
                } else {
                    play_sound(g, false);
                }
            }

            // --- Post Detail Submenu ---
            Event::Selected {
                page: PAGE_POST_DETAIL,
                row: 1,
            } => {
                menu.push(self.send_contact_page());
            }
            Event::Selected {
                page: PAGE_POST_DETAIL,
                row: 2,
            } => {
                let post_id = self.shared.borrow().selected_post_id;
                if let Some(id) = post_id {
                    self.shared.borrow_mut().delete_post(g, id);
                    self.shared.borrow_mut().selected_post_id = None;
                    let profile = self.shared.borrow().active_profile_page;
                    let _ = menu.input(viper::menu::Input::Back);
                    refresh_rows(menu, self.profile_page(profile));
                }
            }

            _ => {}
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Host Unit Tests (`cargo test --lib --target aarch64-apple-darwin`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use capture::{downscale_bgra, encode_bmp_24, strip_viper_rt_dir};
    use feed::{
        ContactReaction, JASON_MODEL_HASH, LUCIA_MODEL_HASH, REACTION_DELAY_MAX_MS,
        REACTION_DELAY_MIN_MS,
    };

    fn sample_feed() -> SnapmaticFeed {
        let mut feed = SnapmaticFeed::default();
        feed.add_post(SnapmaticPost {
            id: 1,
            profile: ProfileId::Jason,
            kind: PostKind::Photo,
            media_files: vec!["media/snap_1.bmp".to_string()],
            caption: "Golden hour in \"Vice Beach\" \\ sunset".to_string(),
            clock: "18:45".to_string(),
            x: 1420.5,
            y: -210.25,
            z: 12.0,
            heading: 95.5,
            likes: 42,
            reactions: vec![ContactReaction {
                contact: "Lucia".to_string(),
                emoji: "<3".to_string(),
            }],
        });
        feed.add_post(SnapmaticPost {
            id: 2,
            profile: ProfileId::Lucia,
            kind: PostKind::Reel,
            media_files: vec![
                "media/reel_2_00.bmp".to_string(),
                "media/reel_2_01.bmp".to_string(),
                "media/reel_2_02.bmp".to_string(),
            ],
            caption: "Trust? <script>alert(1)</script>".to_string(),
            clock: "22:10".to_string(),
            x: 100.0,
            y: 250.0,
            z: 30.0,
            heading: 180.0,
            likes: 88,
            reactions: vec![],
        });
        feed.add_post(SnapmaticPost {
            id: 3,
            profile: ProfileId::Jason,
            kind: PostKind::Reel,
            media_files: vec![],
            caption: "Late night cruise".to_string(),
            clock: "02:30".to_string(),
            x: -50.0,
            y: -1700.0,
            z: 5.0,
            heading: 45.0,
            likes: 64,
            reactions: vec![],
        });
        feed
    }

    #[test]
    fn bmp_24_encoder_headers_dimensions_and_row_padding() {
        // 3x2 image -> raw row = 9 bytes -> padded to 12 bytes (3 zero pad bytes per row).
        // Top row (y=0): red, green, blue
        // Bottom row (y=1): white, black, yellow
        let bgra: Vec<u8> = vec![
            // y=0 (top): R=(0,0,255,255), G=(0,255,0,255), B=(255,0,0,255)
            0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255,
            // y=1 (bottom): White=(255,255,255,255), Black=(0,0,0,255), Yellow=(0,255,255,255)
            255, 255, 255, 255, 0, 0, 0, 255, 0, 255, 255, 255,
        ];
        let bmp = encode_bmp_24(3, 2, &bgra).expect("valid 3x2 BMP");

        // Header magic "BM"
        assert_eq!(&bmp[0..2], b"BM");
        // Total file size = 54 + 2 * 12 = 78
        assert_eq!(bmp.len(), 78);
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 78);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
        // DIB header
        assert_eq!(u32::from_le_bytes(bmp[14..18].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 3);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(bmp[26..28].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 24);
        assert_eq!(u32::from_le_bytes(bmp[30..34].try_into().unwrap()), 0);
        assert_eq!(u32::from_le_bytes(bmp[34..38].try_into().unwrap()), 24);

        // First stored row is bottom row (y=1): White, Black, Yellow + 3 pad bytes
        assert_eq!(
            &bmp[54..66],
            &[255, 255, 255, 0, 0, 0, 0, 255, 255, 0, 0, 0]
        );
        // Second stored row is top row (y=0): Red, Green, Blue + 3 pad bytes
        assert_eq!(
            &bmp[66..78],
            &[0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]
        );

        // Invalid inputs rejected cleanly
        assert!(encode_bmp_24(0, 2, &bgra).is_none());
        assert!(encode_bmp_24(3, 2, &bgra[..10]).is_none());
    }

    #[test]
    fn downscale_preserves_aspect_ratio() {
        let bgra = vec![0xAAu8; 16 * 8 * 4];
        let (w, h, out) = downscale_bgra(16, 8, &bgra, 8).unwrap();
        assert_eq!((w, h), (8, 4));
        assert_eq!(out.len(), 8 * 4 * 4);
    }

    #[test]
    fn feed_json_roundtrip_preserves_all_fields() {
        let original = sample_feed();
        let json = original.to_json();
        let parsed = SnapmaticFeed::from_json(&json).expect("valid feed JSON");

        assert_eq!(parsed.next_id, original.next_id);
        assert_eq!(parsed.posts.len(), original.posts.len());
        assert_eq!(parsed.posts[0].caption, original.posts[0].caption);
        assert_eq!(parsed.posts[0].profile, ProfileId::Jason);
        assert_eq!(parsed.posts[0].reactions.len(), 1);
        assert_eq!(parsed.posts[0].reactions[0].contact, "Lucia");
        assert_eq!(parsed.posts[1].kind, PostKind::Reel);
        assert_eq!(parsed.posts[1].media_files.len(), 3);
        assert_eq!(parsed.posts[1].profile, ProfileId::Lucia);
        assert_eq!(parsed.posts[2].media_files.len(), 0);
    }

    #[test]
    fn protagonist_detection_and_profile_filtering() {
        assert_eq!(
            ProfileId::from_model_hash(JASON_MODEL_HASH),
            ProfileId::Jason
        );
        assert_eq!(
            ProfileId::from_model_hash(LUCIA_MODEL_HASH),
            ProfileId::Lucia
        );
        assert_eq!(
            ProfileId::from_model_hash(0x1234_5678),
            ProfileId::LeonidaLocal
        );

        let feed = sample_feed();
        let jason_posts = feed.posts_for_profile(ProfileId::Jason);
        assert_eq!(jason_posts.len(), 2);
        // Newest first
        assert_eq!(jason_posts[0].id, 3);
        assert_eq!(jason_posts[1].id, 1);

        let lucia_posts = feed.posts_for_profile(ProfileId::Lucia);
        assert_eq!(lucia_posts.len(), 1);
        assert_eq!(lucia_posts[0].id, 2);

        let j_stats = feed.stats_for_profile(ProfileId::Jason);
        assert_eq!(j_stats.photo_count, 1);
        assert_eq!(j_stats.reel_count, 1);
        assert_eq!(j_stats.total_likes, 106);
        assert_eq!(j_stats.total_reactions, 1);
    }

    #[test]
    fn delayed_contact_reactions_schedule_dedup_and_deliver() {
        let mut feed = sample_feed();
        let mut queue = ReactionQueue::default();

        // Lucia already reacted on post #1 -> deduplicated
        assert!(queue.schedule(&feed, 1, "Lucia", 10_000).is_none());

        // Schedule Jason reacting to Lucia's Reel #2
        let delay = queue
            .schedule(&feed, 2, "Jason", 10_000)
            .expect("scheduled");
        assert!((REACTION_DELAY_MIN_MS..=REACTION_DELAY_MAX_MS).contains(&delay));

        // Duplicate pending reaction for same (post, contact) is rejected
        assert!(queue.schedule(&feed, 2, "Jason", 10_500).is_none());

        // Not due yet at 12_000ms
        assert!(queue.process_due(&mut feed, 12_000).is_empty());

        // Due at 10_000 + delay
        let delivered = queue.process_due(&mut feed, 10_000 + delay);
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].contact, "Jason");
        assert_eq!(
            delivered[0].toast_text(),
            "Jason reacted <3 to your Reel!"
        );

        // Post #2 now has the persisted reaction and +1 like
        let post2 = feed.find_post(2).unwrap();
        assert!(post2.has_reaction_from("Jason"));
        assert_eq!(post2.likes, 89);

        // Scheduling again after delivery is still deduplicated
        assert!(queue.schedule(&feed, 2, "Jason", 20_000).is_none());
    }

    #[test]
    fn gallery_html_contains_profiles_media_reels_and_escapes_html() {
        let feed = sample_feed();
        let html = render_gallery_html(&feed);

        assert!(html.contains("@jason_duval"));
        assert!(html.contains("@lucia_caminos"));
        assert!(html.contains("media/snap_1.bmp"));
        assert!(html.contains("media/reel_2_00.bmp|media/reel_2_01.bmp|media/reel_2_02.bmp"));
        assert!(html.contains("Lucia &#10084;&#65039;"));
        // XSS/HTML escaping check
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    }

    #[test]
    fn toml_keybind_seeding_preserves_user_rebinds() {
        let seeded = seed_missing_keybindings_toml("").expect("should seed empty");
        let (cfg, _) = Config::parse(&seeded);
        assert_eq!(cfg.get("keys.snap_photo"), Some("Alt+K"));
        assert_eq!(cfg.get("keys.record_reel"), Some("Alt+R"));

        // Second pass is a no-op
        assert!(seed_missing_keybindings_toml(&seeded).is_none());

        // Existing user rebind is preserved while missing key is added
        let custom = "[keys]\nsnap_photo = \"F9\"\n[mod]\nfoo = \"bar\"\n";
        let merged = seed_missing_keybindings_toml(custom).expect("should add record_reel");
        let (cfg2, _) = Config::parse(&merged);
        assert_eq!(cfg2.get("keys.snap_photo"), Some("F9"));
        assert_eq!(cfg2.get("keys.record_reel"), Some("Alt+R"));
        assert_eq!(cfg2.get("mod.foo"), Some("bar"));
    }

    #[test]
    fn strip_viper_rt_dir_resolves_parent_game_folder() {
        assert_eq!(
            strip_viper_rt_dir(r"D:\GTA6\.viper-rt-abc123\"),
            r"D:\GTA6"
        );
        assert_eq!(strip_viper_rt_dir(r"D:\GTA6\"), r"D:\GTA6");
    }
}
