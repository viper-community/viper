//! Screenshot Mod (`viper_screenshot_mod` v0.1.0) — Steam-style one-tap `F12`
//! (rebindable) full-resolution PNG/BMP screenshots for GTA VI with a pre-launch
//! VIper Launcher setup page (`viper_screenshot_mod.ui.html`).
//!
//! ## Features
//! - **One-Tap Screenshot Hotkey (`take_screenshot`, default `F12`)**:
//!   Auto-seeds `take_screenshot = "F12"` under `[keys]` in `mods/viper_screenshot_mod.toml`
//!   without ever overwriting user rebinds, so it's immediately configurable in
//!   **VIper Launcher -> Key Bindings**.
//! - **Pre-Launch Setup Page (`viper_screenshot_mod.ui.html`)**:
//!   Configure destination folder (default `%USERPROFILE%\Pictures\GTA_Screenshots`),
//!   image format (`PNG` lossless or `BMP` 24-bit), filename prefix (default `GTA6_`),
//!   shutter sound (`On`/`Off`), and saved toast notification (`On`/`Off`) before launching GTA VI.
//! - **Full-Resolution Live Game Window Capture**:
//!   Zero-import PEB-resolved `user32.dll` + `gdi32.dll` + `kernelbase`/`kernel32` capture
//!   with recursive folder creation and timestamped filenames (`GTA6_YYYYMMDD_HHMMSS_001.png`).

#![cfg_attr(not(test), no_std)]
#![cfg_attr(test, allow(dead_code))]

extern crate alloc;

mod capture;

use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
#[cfg(not(test))]
use alloc::vec::Vec;
use core::cell::RefCell;

use capture::{
    capture_window_bgra, encode_bmp_24, encode_png_rgb, ensure_dir_all, expand_path,
    format_screenshot_filename, get_local_time, join_path, path_exists, sanitize_prefix,
    write_file_raw, DEFAULT_OUTPUT_DIR, DEFAULT_PREFIX,
};
use viper::audio;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Game, Key, Mod};
use viper_rt::config::{self, Config};
#[cfg(not(test))]
use viper_rt::sys;

#[cfg(not(test))]
viper::register!(register);

const MOD_VERSION: &str = "0.1.0";
const DEFAULT_KEY_TAKE_SCREENSHOT: &str = "F12";
#[cfg(not(test))]
const TOML_REL_PATH: &str = "mods\\viper_screenshot_mod.toml";
#[cfg(not(test))]
const DLL_REL_PATH: &str = "mods\\viper_screenshot_mod.dll";

/// Verified GTA VI 1.0.2.1 HUD frontend sound set & cue hashes.
const MENU_SOUNDS: u32 = 0xC39B_8368;
const SOUND_OK: u32 = 0x2290_93E8;
const SOUND_NO: u32 = 0x9437_2832;

// Menu page & row indices.
const PAGE_MAIN: u32 = 0;
const ROW_TAKE_NOW: usize = 0;
const ROW_FORMAT: usize = 1;
const ROW_SHUTTER_SOUND: usize = 2;
const ROW_TOAST: usize = 3;

// ---------------------------------------------------------------------------
// Settings & Image Format
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Bmp,
}

impl ImageFormat {
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("bmp") {
            Self::Bmp
        } else {
            Self::Png
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Bmp => "bmp",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG (Lossless)",
            Self::Bmp => "BMP (24-bit)",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Png => Self::Bmp,
            Self::Bmp => Self::Png,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenshotSettings {
    pub output_dir: String,
    pub format: ImageFormat,
    pub prefix: String,
    pub shutter_sound: bool,
    pub toast_notifications: bool,
}

impl Default for ScreenshotSettings {
    fn default() -> Self {
        Self {
            output_dir: DEFAULT_OUTPUT_DIR.to_string(),
            format: ImageFormat::Png,
            prefix: DEFAULT_PREFIX.to_string(),
            shutter_sound: true,
            toast_notifications: true,
        }
    }
}

impl ScreenshotSettings {
    /// Parses settings from a `Config`, reading `[mod]` first and falling back
    /// to `[settings]` if a user manually wrote a `[settings]` section.
    pub fn from_config(cfg: &Config) -> Self {
        let mut s = Self::default();
        let get_str = |key: &str| -> Option<&str> {
            cfg.get(&format!("mod.{key}"))
                .or_else(|| cfg.get(&format!("settings.{key}")))
        };

        if let Some(dir) = get_str("output_dir") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                s.output_dir = trimmed.to_string();
            }
        }
        if let Some(fmt) = get_str("format") {
            s.format = ImageFormat::parse(fmt);
        }
        if let Some(prefix) = get_str("prefix") {
            let trimmed = prefix.trim();
            if !trimmed.is_empty() {
                s.prefix = sanitize_prefix(trimmed);
            }
        }
        if let Some(v) = get_str("shutter_sound").and_then(config::parse_bool) {
            s.shutter_sound = v;
        }
        if let Some(v) = get_str("toast_notifications").and_then(config::parse_bool) {
            s.toast_notifications = v;
        }
        s
    }

    /// Reads initial `[mod]` settings from VIper's registration handle `Mod`.
    fn apply_from_mod(&mut self, m: &mut Mod) {
        if let Some(dir) = m.setting("output_dir") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                self.output_dir = trimmed.to_string();
            }
        }
        if let Some(fmt) = m.setting("format") {
            self.format = ImageFormat::parse(fmt);
        }
        if let Some(prefix) = m.setting("prefix") {
            let trimmed = prefix.trim();
            if !trimmed.is_empty() {
                self.prefix = sanitize_prefix(trimmed);
            }
        }
        if let Some(v) = m.setting_bool("shutter_sound") {
            self.shutter_sound = v;
        }
        if let Some(v) = m.setting_bool("toast_notifications") {
            self.toast_notifications = v;
        }
    }
}

// ---------------------------------------------------------------------------
// TOML Seeding & Sync (`mods/viper_screenshot_mod.toml`)
// ---------------------------------------------------------------------------

/// Seeds missing `[keys] take_screenshot = "F12"` and missing `[mod]` defaults
/// into `mods/viper_screenshot_mod.toml` without ever overwriting existing user values.
pub fn seed_missing_toml_defaults(existing: &str) -> Option<String> {
    let (mut cfg, _) = Config::parse(existing);
    let mut changed = false;

    if cfg.get("keys.take_screenshot").is_none() {
        cfg.set("keys.take_screenshot", DEFAULT_KEY_TAKE_SCREENSHOT);
        changed = true;
    }

    let defaults = ScreenshotSettings::default();
    let has_setting = |c: &Config, k: &str| {
        c.get(&format!("mod.{k}")).is_some() || c.get(&format!("settings.{k}")).is_some()
    };

    if !has_setting(&cfg, "output_dir") {
        cfg.set("mod.output_dir", &defaults.output_dir);
        changed = true;
    }
    if !has_setting(&cfg, "format") {
        cfg.set("mod.format", defaults.format.as_str());
        changed = true;
    }
    if !has_setting(&cfg, "prefix") {
        cfg.set("mod.prefix", &defaults.prefix);
        changed = true;
    }
    if !has_setting(&cfg, "shutter_sound") {
        cfg.set(
            "mod.shutter_sound",
            if defaults.shutter_sound {
                "true"
            } else {
                "false"
            },
        );
        changed = true;
    }
    if !has_setting(&cfg, "toast_notifications") {
        cfg.set(
            "mod.toast_notifications",
            if defaults.toast_notifications {
                "true"
            } else {
                "false"
            },
        );
        changed = true;
    }

    changed.then(|| cfg.to_toml())
}

/// Updates `[mod]` settings in an existing TOML string while preserving all `[keys]`
/// and any other entries untouched.
pub fn update_toml_settings(existing: &str, settings: &ScreenshotSettings) -> String {
    let (mut cfg, _) = Config::parse(existing);
    if cfg.get("keys.take_screenshot").is_none() {
        cfg.set("keys.take_screenshot", DEFAULT_KEY_TAKE_SCREENSHOT);
    }
    cfg.set("mod.output_dir", &settings.output_dir);
    cfg.set("mod.format", settings.format.as_str());
    cfg.set("mod.prefix", &settings.prefix);
    cfg.set(
        "mod.shutter_sound",
        if settings.shutter_sound {
            "true"
        } else {
            "false"
        },
    );
    cfg.set(
        "mod.toast_notifications",
        if settings.toast_notifications {
            "true"
        } else {
            "false"
        },
    );
    cfg.to_toml()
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
fn candidate_base_dirs() -> Vec<Vec<u16>> {
    let mut out = Vec::new();
    let dir = sys::exe_dir();
    if dir.is_empty() {
        return out;
    }
    out.push(dir.clone());
    if let Some(parent) = parent_wide_dir(&dir) {
        let parent_dll = sys::WidePath::join(&[&parent], DLL_REL_PATH);
        if sys::file_attributes(&parent_dll).is_some() {
            out.push(parent);
        }
    }
    out
}

#[cfg(not(test))]
fn seed_toml_in_dir(base_dir: &[u16]) -> Option<String> {
    if base_dir.is_empty() {
        return None;
    }
    let mods_dir = sys::WidePath::join(&[base_dir], "mods");
    if sys::file_attributes(&mods_dir).is_none() {
        return None;
    }
    let toml_path = sys::WidePath::join(&[base_dir], TOML_REL_PATH);
    let existing = sys::read_file(&toml_path, 64 * 1024)
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default();
    if let Some(updated) = seed_missing_toml_defaults(&existing) {
        let _ = sys::write_file_atomic(&toml_path, updated.as_bytes());
        return Some(updated);
    }
    Some(existing)
}

#[cfg(not(test))]
fn ensure_launcher_toml_seeded_and_read() -> Option<ScreenshotSettings> {
    let mut latest_text: Option<String> = None;
    for base in candidate_base_dirs() {
        if let Some(text) = seed_toml_in_dir(&base) {
            // Prefer the parent dir's TOML if present (where the launcher writes pre-launch settings).
            latest_text = Some(text);
        }
    }
    latest_text.map(|text| {
        let (cfg, _) = Config::parse(&text);
        ScreenshotSettings::from_config(&cfg)
    })
}

#[cfg(not(test))]
fn persist_settings_to_toml(settings: &ScreenshotSettings) {
    for base in candidate_base_dirs() {
        let mods_dir = sys::WidePath::join(&[&base], "mods");
        if sys::file_attributes(&mods_dir).is_none() {
            continue;
        }
        let toml_path = sys::WidePath::join(&[&base], TOML_REL_PATH);
        let existing = sys::read_file(&toml_path, 64 * 1024)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        let updated = update_toml_settings(&existing, settings);
        let _ = sys::write_file_atomic(&toml_path, updated.as_bytes());
    }
}

// ---------------------------------------------------------------------------
// Runtime State & Capture Action
// ---------------------------------------------------------------------------

struct ScreenshotState {
    settings: ScreenshotSettings,
    session_count: u32,
    last_saved_name: Option<String>,
    last_resolution: Option<(u32, u32)>,
}

impl Default for ScreenshotState {
    fn default() -> Self {
        Self {
            settings: ScreenshotSettings::default(),
            session_count: 0,
            last_saved_name: None,
            last_resolution: None,
        }
    }
}

impl ScreenshotState {
    fn expanded_output_dir(&self) -> String {
        expand_path(&self.settings.output_dir)
    }

    fn take_screenshot(&mut self, g: &Game<'_>) {
        let dest_dir = self.expanded_output_dir();
        if !ensure_dir_all(&dest_dir) {
            viper::log!(
                "screenshot-mod: failed to create destination folder '{}'",
                dest_dir
            );
            if self.settings.shutter_sound {
                play_sound(g, false);
            }
            if self.settings.toast_notifications {
                let _ = g.notify("Screenshot failed: could not create destination folder.");
            }
            return;
        }

        let Some((width, height, bgra)) = capture_window_bgra() else {
            viper::log!("screenshot-mod: window capture unavailable (minimized or exclusive fullscreen)");
            if self.settings.shutter_sound {
                play_sound(g, false);
            }
            if self.settings.toast_notifications {
                let _ = g.notify("Screenshot failed: game window capture unavailable.");
            }
            return;
        };

        let encoded = match self.settings.format {
            ImageFormat::Png => encode_png_rgb(width, height, &bgra),
            ImageFormat::Bmp => encode_bmp_24(width, height, &bgra),
        };
        let Some(bytes) = encoded else {
            viper::log!("screenshot-mod: encoder failed for {}x{}", width, height);
            if self.settings.shutter_sound {
                play_sound(g, false);
            }
            if self.settings.toast_notifications {
                let _ = g.notify("Screenshot failed: image encoding error.");
            }
            return;
        };

        let ts = get_local_time();
        let ext = self.settings.format.as_str();
        let mut chosen_name = format_screenshot_filename(&self.settings.prefix, &ts, 1, ext);
        let mut full_path = join_path(&dest_dir, &chosen_name);
        for seq in 1..=999u32 {
            let candidate = format_screenshot_filename(&self.settings.prefix, &ts, seq, ext);
            let candidate_path = join_path(&dest_dir, &candidate);
            if !path_exists(&candidate_path) {
                chosen_name = candidate;
                full_path = candidate_path;
                break;
            }
        }

        if !write_file_raw(&full_path, &bytes) {
            viper::log!("screenshot-mod: failed to write '{}'", full_path);
            if self.settings.shutter_sound {
                play_sound(g, false);
            }
            if self.settings.toast_notifications {
                let _ = g.notify("Screenshot failed: could not write file.");
            }
            return;
        }

        self.session_count = self.session_count.saturating_add(1);
        self.last_saved_name = Some(chosen_name.clone());
        self.last_resolution = Some((width, height));

        viper::log!(
            "screenshot-mod: saved '{}' ({}x{}, {} bytes)",
            full_path,
            width,
            height,
            bytes.len()
        );

        if self.settings.shutter_sound {
            play_sound(g, true);
        }
        if self.settings.toast_notifications {
            let _ = g.notify(&format!("Screenshot saved: {chosen_name} ({width}x{height})"));
        }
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
    m.description("One-tap F12 (rebindable) full-resolution PNG/BMP screenshots with pre-launch folder setup.");

    let mut initial_state = ScreenshotState::default();
    initial_state.settings.apply_from_mod(m);
    let shared = Rc::new(RefCell::new(initial_state));

    // Standardized Mod Menu (auto-assigned a non-conflicting F-key by VIper Launcher).
    m.mod_menu(ScreenshotMenu {
        shared: shared.clone(),
    });

    // One-tap screenshot hotkey (`F12` by default, auto-seeded into `mods/viper_screenshot_mod.toml`).
    {
        let s = shared.clone();
        m.action("take_screenshot", Key::F12, move |g| {
            s.borrow_mut().take_screenshot(g);
            Ok(())
        });
    }

    // Seed TOML defaults & load pre-launch settings on world entry.
    {
        let s = shared.clone();
        m.on_start(move |_g| {
            #[cfg(not(test))]
            if let Some(disk_settings) = ensure_launcher_toml_seeded_and_read() {
                s.borrow_mut().settings = disk_settings;
            }

            let st = s.borrow();
            viper::log!(
                "screenshot-mod v{MOD_VERSION}: ready (dir='{}', format={}, prefix='{}', sound={}, toast={})",
                st.expanded_output_dir(),
                st.settings.format.as_str(),
                st.settings.prefix,
                st.settings.shutter_sound,
                st.settings.toast_notifications,
            );
            Ok(())
        });
    }

    m.on_unload(|_g| {
        viper::log!("screenshot-mod v{MOD_VERSION}: unloaded cleanly");
        Ok(())
    });
}

// ---------------------------------------------------------------------------
// In-Game Mod Menu (`Screenshot Mod v0.1.0`)
// ---------------------------------------------------------------------------

struct ScreenshotMenu {
    shared: Rc<RefCell<ScreenshotState>>,
}

impl ScreenshotMenu {
    fn main_page(&self) -> Page {
        let st = self.shared.borrow();
        let expanded_dir = st.expanded_output_dir();
        let short_dir = expanded_dir
            .rsplit('\\')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&expanded_dir);
        let session_desc = match (&st.last_saved_name, st.last_resolution) {
            (Some(name), Some((w, h))) => format!("Last saved: {name} ({w}x{h})"),
            (Some(name), None) => format!("Last saved: {name}"),
            _ => String::from("Press F12 anytime to capture a full-resolution screenshot."),
        };

        Page::new(
            PAGE_MAIN,
            format!("Screenshot Mod v{MOD_VERSION}"),
            vec![
                Row::action("Take Screenshot Now")
                    .detail(format!("{DEFAULT_KEY_TAKE_SCREENSHOT} · {}", st.settings.format.as_str().to_ascii_uppercase()))
                    .description("Capture a full-resolution screenshot of the live GTA VI window immediately."),
                Row::action("Image Format")
                    .detail(st.settings.format.label())
                    .description("Switch between lossless PNG (recommended) and uncompressed 24-bit BMP."),
                Row::toggle("Shutter Sound", st.settings.shutter_sound)
                    .description("Play a camera confirmation sound when a screenshot is saved."),
                Row::toggle("Saved Toast Notification", st.settings.toast_notifications)
                    .description("Show an on-screen toast notification with the saved filename and resolution."),
                Row::action("Destination Folder")
                    .detail(short_dir)
                    .description(format!("Saves to: {expanded_dir} (change in VIper Launcher setup page).")),
                Row::action("Filename Prefix")
                    .detail(&st.settings.prefix)
                    .description(format!(
                        "Example: {}20261208_221500_001.{} (change in VIper Launcher setup page).",
                        st.settings.prefix,
                        st.settings.format.as_str()
                    )),
                Row::action("Session Screenshots")
                    .detail(format!("{}", st.session_count))
                    .description(session_desc),
            ],
        )
    }
}

impl MenuHandler for ScreenshotMenu {
    fn open(&mut self, _g: &Game<'_>) -> viper::Result<Page> {
        Ok(self.main_page())
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, ev: Event) -> viper::Result<()> {
        match ev {
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_TAKE_NOW,
            } => {
                self.shared.borrow_mut().take_screenshot(g);
                refresh_rows(menu, self.main_page());
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_FORMAT,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.settings.format = st.settings.format.toggle();
                    #[cfg(not(test))]
                    persist_settings_to_toml(&st.settings);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page());
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_SHUTTER_SOUND,
                on,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.settings.shutter_sound = on;
                    #[cfg(not(test))]
                    persist_settings_to_toml(&st.settings);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page());
            }
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_TOAST,
                on,
            } => {
                {
                    let mut st = self.shared.borrow_mut();
                    st.settings.toast_notifications = on;
                    #[cfg(not(test))]
                    persist_settings_to_toml(&st.settings);
                }
                play_sound(g, true);
                refresh_rows(menu, self.main_page());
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
    use crate::capture::{adler32, crc32_ieee, expand_env_vars, SystemTime};
    use alloc::vec::Vec;

    fn read_u32_be(bytes: &[u8]) -> u32 {
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    fn decompress_stored_zlib(zlib: &[u8]) -> Vec<u8> {
        assert!(zlib.len() >= 6, "zlib stream too short");
        let cmf = zlib[0];
        let flg = zlib[1];
        assert_eq!(cmf, 0x78);
        assert_eq!(((cmf as u16) * 256 + (flg as u16)) % 31, 0);

        let mut pos = 2usize;
        let mut raw = Vec::new();
        loop {
            assert!(pos + 5 <= zlib.len() - 4, "truncated deflate block header");
            let hdr = zlib[pos];
            let bfinal = hdr & 1;
            let btype = (hdr >> 1) & 0x03;
            assert_eq!(btype, 0, "expected stored deflate block");
            let len = u16::from_le_bytes([zlib[pos + 1], zlib[pos + 2]]);
            let nlen = u16::from_le_bytes([zlib[pos + 3], zlib[pos + 4]]);
            assert_eq!(len, !nlen, "NLEN mismatch in stored block");
            pos += 5;
            let end = pos + len as usize;
            assert!(end <= zlib.len() - 4, "stored block exceeds zlib payload");
            raw.extend_from_slice(&zlib[pos..end]);
            pos = end;
            if bfinal == 1 {
                break;
            }
        }
        assert_eq!(pos, zlib.len() - 4, "trailing bytes before Adler-32");
        let stored_adler = read_u32_be(&zlib[pos..pos + 4]);
        assert_eq!(stored_adler, adler32(&raw), "Adler-32 mismatch");
        raw
    }

    #[test]
    fn png_encoder_produces_valid_spec_compliant_image() {
        // 3x2 BGRA image with distinct pixel colors
        let width = 3u32;
        let height = 2u32;
        let bgra: Vec<u8> = vec![
            // Row 0: Red(255,0,0), Green(0,255,0), Blue(0,0,255) in BGRA
            0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255,
            // Row 1: White, Gray(10,20,30), Black
            255, 255, 255, 255, 30, 20, 10, 255, 0, 0, 0, 255,
        ];

        let png = encode_png_rgb(width, height, &bgra).expect("encode_png_rgb failed");

        // 1. PNG Signature
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        // 2. IHDR chunk
        let ihdr_len = read_u32_be(&png[8..12]);
        assert_eq!(ihdr_len, 13);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(read_u32_be(&png[16..20]), width);
        assert_eq!(read_u32_be(&png[20..24]), height);
        assert_eq!(png[24], 8); // 8-bit
        assert_eq!(png[25], 2); // Truecolor RGB
        assert_eq!(png[26], 0); // Deflate
        assert_eq!(png[27], 0); // Adaptive filter
        assert_eq!(png[28], 0); // No interlace
        let ihdr_crc = read_u32_be(&png[29..33]);
        assert_eq!(ihdr_crc, crc32_ieee(&png[12..29]));

        // 3. IDAT chunk
        let idat_len = read_u32_be(&png[33..37]) as usize;
        assert_eq!(&png[37..41], b"IDAT");
        let idat_data = &png[41..41 + idat_len];
        let idat_crc = read_u32_be(&png[41 + idat_len..45 + idat_len]);
        assert_eq!(idat_crc, crc32_ieee(&png[37..41 + idat_len]));

        let raw = decompress_stored_zlib(idat_data);
        // Expected scanlines: filter=0 + RGB pixels
        let expected_raw: Vec<u8> = vec![
            0, 255, 0, 0, 0, 255, 0, 0, 0, 255, // Row 0
            0, 255, 255, 255, 10, 20, 30, 0, 0, 0, // Row 1
        ];
        assert_eq!(raw, expected_raw);

        // 4. IEND chunk
        let iend_off = 45 + idat_len;
        assert_eq!(png.len(), iend_off + 12);
        assert_eq!(read_u32_be(&png[iend_off..iend_off + 4]), 0);
        assert_eq!(&png[iend_off + 4..iend_off + 8], b"IEND");
        assert_eq!(
            read_u32_be(&png[iend_off + 8..iend_off + 12]),
            0xAE42_6082
        );
        assert_eq!(crc32_ieee(b"IEND"), 0xAE42_6082);
    }

    #[test]
    fn png_encoder_handles_multi_block_deflate_payload() {
        // 200x120 => 120 * (1 + 600) = 72,120 raw bytes (> 65,535 -> 2 stored blocks)
        let width = 200u32;
        let height = 120u32;
        let mut bgra = vec![0u8; (width * height * 4) as usize];
        for i in 0..(width * height) as usize {
            bgra[i * 4] = (i & 0xFF) as u8;
            bgra[i * 4 + 1] = ((i >> 3) & 0xFF) as u8;
            bgra[i * 4 + 2] = ((i >> 6) & 0xFF) as u8;
            bgra[i * 4 + 3] = 255;
        }

        let png = encode_png_rgb(width, height, &bgra).expect("multi-block png failed");
        let idat_len = read_u32_be(&png[33..37]) as usize;
        let idat_crc = read_u32_be(&png[41 + idat_len..45 + idat_len]);
        assert_eq!(idat_crc, crc32_ieee(&png[37..41 + idat_len]));

        let raw = decompress_stored_zlib(&png[41..41 + idat_len]);
        assert_eq!(raw.len(), (height as usize) * (1 + (width as usize) * 3));
        // Spot-check first and last pixels
        assert_eq!(raw[0], 0); // filter byte row 0
        assert_eq!(&raw[1..4], &[0, 0, 0]);
        let last_row = (height as usize - 1) * (1 + (width as usize) * 3);
        assert_eq!(raw[last_row], 0);
        let last_idx = (width * height - 1) as usize;
        assert_eq!(
            &raw[raw.len() - 3..],
            &[
                ((last_idx >> 6) & 0xFF) as u8,
                ((last_idx >> 3) & 0xFF) as u8,
                (last_idx & 0xFF) as u8
            ]
        );
    }

    #[test]
    fn bmp_encoder_produces_valid_24bit_padded_bitmap() {
        // 3x2 image -> raw row = 9 bytes -> padded stride = 12 bytes (3 bytes padding)
        let width = 3u32;
        let height = 2u32;
        let bgra: Vec<u8> = vec![
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, // top row
            1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, // bottom row
        ];
        let bmp = encode_bmp_24(width, height, &bgra).expect("encode_bmp_24 failed");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 12 * 2);
        assert_eq!(
            u32::from_le_bytes([bmp[2], bmp[3], bmp[4], bmp[5]]),
            bmp.len() as u32
        );
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54);
        assert_eq!(i32::from_le_bytes([bmp[18], bmp[19], bmp[20], bmp[21]]), 3);
        assert_eq!(i32::from_le_bytes([bmp[22], bmp[23], bmp[24], bmp[25]]), 2);
        assert_eq!(u16::from_le_bytes([bmp[28], bmp[29]]), 24);
        // First stored row is bottom row (1,2,3, 4,5,6, 7,8,9 + 3 pad zeros)
        assert_eq!(&bmp[54..66], &[1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0]);
        // Second stored row is top row
        assert_eq!(&bmp[66..78], &[10, 20, 30, 40, 50, 60, 70, 80, 90, 0, 0, 0]);
    }

    #[test]
    fn env_path_expansion_handles_userprofile_and_localappdata() {
        let lookup = |name: &str| match name {
            "USERPROFILE" => Some(String::from("C:\\Profiles\\Player")),
            "LOCALAPPDATA" => Some(String::from("C:\\Profiles\\Player\\AppData\\Local")),
            _ => None,
        };

        assert_eq!(
            expand_env_vars(DEFAULT_OUTPUT_DIR, lookup),
            "C:\\Profiles\\Player\\Pictures\\GTA_Screenshots"
        );
        assert_eq!(
            expand_env_vars("%LOCALAPPDATA%/GTA6/Shots/", lookup),
            "C:\\Profiles\\Player\\AppData\\Local\\GTA6\\Shots"
        );
        assert_eq!(
            expand_env_vars("D:/Captures/GTA_VI/", lookup),
            "D:\\Captures\\GTA_VI"
        );
        assert_eq!(
            expand_env_vars("%UNKNOWN_VAR%\\Shots", lookup),
            "%UNKNOWN_VAR%\\Shots"
        );
    }

    #[test]
    fn timestamp_filename_formatting_and_prefix_sanitization() {
        let ts = SystemTime {
            year: 2026,
            month: 12,
            day_of_week: 2,
            day: 8,
            hour: 22,
            minute: 15,
            second: 4,
            milliseconds: 123,
        };

        assert_eq!(
            format_screenshot_filename("GTA6_", &ts, 1, "png"),
            "GTA6_20261208_221504_001.png"
        );
        assert_eq!(
            format_screenshot_filename("Vice:City*Shots/", &ts, 42, "BMP"),
            "ViceCityShots_20261208_221504_042.bmp".replace("Shots_", "Shots")
        );
        assert_eq!(
            format_screenshot_filename("   <>:*?  ", &ts, 7, "png"),
            "GTA6_20261208_221504_007.png"
        );
    }

    #[test]
    fn toml_seeding_and_settings_parsing() {
        // 1. Empty TOML seeds F12 + all default [mod] settings
        let seeded = seed_missing_toml_defaults("").expect("should seed empty TOML");
        let (cfg, problems) = Config::parse(&seeded);
        assert!(problems.is_empty(), "unexpected TOML problems: {problems:?}");
        assert_eq!(cfg.get("keys.take_screenshot"), Some("F12"));
        let parsed = ScreenshotSettings::from_config(&cfg);
        assert_eq!(parsed, ScreenshotSettings::default());

        // 2. Idempotent once seeded
        assert!(seed_missing_toml_defaults(&seeded).is_none());

        // 3. Never overwrites existing user keybind or custom settings
        let custom = r#"
[keys]
take_screenshot = "Ctrl+F11"
menu = "F9"

[mod]
output_dir = "D:\\MyShots\\GTA6"
format = "bmp"
prefix = "Sora_"
shutter_sound = false
toast_notifications = false
"#;
        assert!(seed_missing_toml_defaults(custom).is_none());
        let (custom_cfg, _) = Config::parse(custom);
        let custom_settings = ScreenshotSettings::from_config(&custom_cfg);
        assert_eq!(custom_settings.output_dir, "D:\\MyShots\\GTA6");
        assert_eq!(custom_settings.format, ImageFormat::Bmp);
        assert_eq!(custom_settings.prefix, "Sora_");
        assert!(!custom_settings.shutter_sound);
        assert!(!custom_settings.toast_notifications);

        // 4. [settings] fallback section is also supported
        let legacy_section = r#"
[settings]
output_dir = "E:\\Screens"
format = "bmp"
prefix = "Shot_"
shutter_sound = false
toast_notifications = true
"#;
        let (legacy_cfg, _) = Config::parse(legacy_section);
        let legacy_settings = ScreenshotSettings::from_config(&legacy_cfg);
        assert_eq!(legacy_settings.output_dir, "E:\\Screens");
        assert_eq!(legacy_settings.format, ImageFormat::Bmp);
        assert_eq!(legacy_settings.prefix, "Shot_");
        assert!(!legacy_settings.shutter_sound);
        assert!(legacy_settings.toast_notifications);

        // 5. Updating settings preserves user hotkeys
        let mut updated_settings = custom_settings.clone();
        updated_settings.format = ImageFormat::Png;
        updated_settings.shutter_sound = true;
        let roundtrip = update_toml_settings(custom, &updated_settings);
        let (rt_cfg, _) = Config::parse(&roundtrip);
        assert_eq!(rt_cfg.get("keys.take_screenshot"), Some("Ctrl+F11"));
        assert_eq!(rt_cfg.get("keys.menu"), Some("F9"));
        assert_eq!(rt_cfg.get("mod.format"), Some("png"));
        assert_eq!(rt_cfg.get("mod.shutter_sound"), Some("true"));
    }
}
