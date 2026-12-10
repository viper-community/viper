//! Mod menus with a controller, for every mod by default.
//!
//! - **Open:** hold both sticks in (L3 + R3). With one mod menu running it opens at once; with
//!   several, one mod shows a "VIper Mods" picker and the chosen mod opens its own menu. The same
//!   chord closes an open menu. `[viper] pad_menu = false` turns the chord off.
//! - **Which mod:** mods built on different VIper revisions run side by side. Each lists its
//!   controller-menu level on the bus ([`PAD_LEVEL`]; older mods list none), and the first mod with
//!   the highest level hosts the chord and the picker ([`host_of`]). It moves its menu entry to the
//!   front of the bus, where older mods look for the host, so they leave the chord to it. While
//!   any menu is up it relays the pad it reads to the bus, so an older mod's menu opened from the
//!   picker can be driven by a pad only the newer mod sees. Mods from before controller menus
//!   aren't listed.
//! - **In a menu:** D-pad or left stick move, A / Cross selects, B / Circle goes back (closes on
//!   the first page), LB / RB (L1 / R1) page.
//!
//! The pad is read below the game's controls, so an open menu can keep the pad's game actions
//! disabled and still see every press. The sources below all describe the same physical pad, so
//! they are combined, never counted twice.
//! GameInput and game-device presses are ignored while a key or mouse button is down, so a runtime
//! that turns keys into pad buttons never steers a menu through them twice.
//!
//! Sources, any of which may be missing on a PC: XInput (Xbox pads), the bus (input mods),
//! GameInput (the game's pad API, whatever the runtime puts behind it), and the game's own pad
//! devices (what the game took from the platform, before its controls: LARP's native DualSense
//! shows up here whatever path it takes). A menu logs one `pad sources:` line when it opens.
//!
//! Keys and buttons that work a menu keep the game's controls disabled until they are let go,
//! so closing a menu with a held Backspace / Esc / B never reaches the game as a punch or pause.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use viper_rt::bus;
use viper_rt::keys::KeyTable;
use viper_rt::pad::{self, PadState};

use crate::menu::{Event, Menu, MenuHandler, Page, Row};
use crate::{Game, Result};

/// Both sticks in.
pub(crate) const CHORD: u16 = pad::BTN_LEFT_THUMB | pad::BTN_RIGHT_THUMB;

/// Whether any key or mouse button is down.
fn keyboard_busy(table: &KeyTable) -> bool {
    (1u8..=0xFE).any(|vk| table.vk_down(vk))
}

/// One tick's readings of the player's pad, from every source the menus know.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sources {
    /// XInput pads, the raw buttons input mods publish on the bus, test injections.
    pub xinput_bus: PadState,
    /// GameInput's current gamepad reading (`None`: no GameInput or no reading).
    pub gameinput: Option<PadState>,
    /// The game's own pad devices (`None`: not this game build, or no pad connected).
    pub device: Option<PadState>,
    /// A key or mouse button is down: the runtime may be turning keys into pad buttons.
    pub keyboard_busy: bool,
}

impl Sources {
    /// Reads every source now.
    pub(crate) fn read(table: &KeyTable, now: u64) -> Self {
        Sources {
            xinput_bus: pad::read_game_pad(now),
            gameinput: pad::read_gameinput().map(|g| g.to_pad_state()),
            device: pad::read_game_devices(),
            keyboard_busy: keyboard_busy(table),
        }
    }

    /// The pad the menus act on. XInput and the bus always count. GameInput and the game's
    /// devices are where a runtime's keyboard stand-in pad shows up too (LARP turns Enter,
    /// Backspace, Esc and the arrows into A, B, Menu and the D-pad), so they are left out while a
    /// key is down: the keyboard already drives the menu as keys.
    pub(crate) fn pad(&self) -> PadState {
        let mut s = self.xinput_bus;
        if !self.keyboard_busy {
            for p in [self.gameinput, self.device].into_iter().flatten() {
                s = combine(s, p);
            }
        }
        s
    }

    /// One log line naming every source and what it reads, e.g. `pad sources: xinput/bus none,
    /// gameinput reading 0x0000, game pad 0x1000, keyboard idle`.
    pub(crate) fn describe(&self, gameinput_status: &str) -> String {
        use core::fmt::Write;
        let mut out = String::from("pad sources: xinput/bus ");
        let x = self.xinput_bus;
        if x.connected {
            let _ = write!(out, "{:#06x}", x.buttons);
        } else {
            out.push_str("none");
        }
        out.push_str(", gameinput ");
        match self.gameinput {
            Some(g) => {
                let _ = write!(out, "{:#06x}", g.buttons);
            }
            None => out.push_str(gameinput_status),
        }
        out.push_str(", game pad ");
        match self.device {
            Some(d) => {
                let _ = write!(out, "{:#06x}", d.buttons);
            }
            None => out.push_str("none"),
        }
        out.push_str(if self.keyboard_busy { ", keyboard busy" } else { ", keyboard idle" });
        out
    }
}

/// The player's pad for the menus: every source combined ([`Sources::pad`]).
pub(crate) fn menu_pad(table: &KeyTable, now: u64) -> PadState {
    Sources::read(table, now).pad()
}

/// Virtual keys a menu reads as navigation (arrows, Enter, Esc, Backspace, Page Up/Down, the
/// numpad's 0/2/4/5/6/8). Runtimes and input mods turn some of them into game actions too
/// (LARP: Backspace = B, a punch on foot), so the menu holds the game's controls back until they
/// are let go.
pub(crate) const MENU_VKS: [u8; 15] = [0x25, 0x26, 0x27, 0x28, 0x0D, 0x1B, 0x08, 0x21, 0x22, 0x60, 0x62, 0x64, 0x65, 0x66, 0x68];

/// Pad buttons a menu reads (D-pad, A, B, LB, RB, both sticks in).
pub(crate) const MENU_BUTTONS: u16 = pad::BTN_DPAD_UP
    | pad::BTN_DPAD_DOWN
    | pad::BTN_DPAD_LEFT
    | pad::BTN_DPAD_RIGHT
    | pad::BTN_A
    | pad::BTN_B
    | pad::BTN_LB
    | pad::BTN_RB
    | CHORD;

/// Whether a key or button that worked the menu is still held: a menu key, one of `bound` (the
/// menu's own hotkeys), or a menu button on the pad.
pub(crate) fn menu_input_held(table: &KeyTable, bound: &[u8], pad: &PadState) -> bool {
    MENU_VKS.iter().chain(bound).any(|&vk| table.vk_down(vk)) || pad.buttons & MENU_BUTTONS != 0
}

/// Both readings of the same pad: buttons held in either, the stronger stick and trigger.
fn combine(a: PadState, b: PadState) -> PadState {
    let stronger = |x: i16, y: i16| if y.unsigned_abs() > x.unsigned_abs() { y } else { x };
    PadState {
        buttons: a.buttons | b.buttons,
        left_stick_x: stronger(a.left_stick_x, b.left_stick_x),
        left_stick_y: stronger(a.left_stick_y, b.left_stick_y),
        left_trigger: a.left_trigger.max(b.left_trigger),
        right_trigger: a.right_trigger.max(b.right_trigger),
        connected: a.connected || b.connected,
    }
}

/// Edge detection for the open/close chord.
#[derive(Default)]
pub(crate) struct Chord {
    down: bool,
}

impl Chord {
    /// `true` once when both sticks go in together.
    pub(crate) fn pressed(&mut self, held: bool) -> bool {
        let edge = held && !self.down;
        self.down = held;
        edge
    }
}

/// A mod menu on the bus: `(mod, its menu action, title)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub module: String,
    pub action: String,
    pub title: String,
}

/// This framework's controller-menu level, listed on the bus as [`bus::KIND_PAD_HOST`]. Level 1:
/// reads the game's own pad devices (a native DualSense under LARP), takes the chord and the picker
/// over from older mods, and relays the pad to their menus. Older mods list no level (0).
pub(crate) const PAD_LEVEL: u32 = 1;

/// Every running mod menu on the bus (`exports`), in bus order.
pub(crate) fn menus_of(exports: &[bus::ExportInfo]) -> Vec<Entry> {
    exports
        .iter()
        .filter(|e| e.kind == bus::KIND_MENU && e.running)
        .map(|e| Entry { module: e.module.clone(), action: e.name.clone(), title: e.help.clone() })
        .collect()
}

/// The mod that owns the L3 + R3 chord and shows the picker: of the running mods with a menu,
/// the first in bus order among those with the highest [`PAD_LEVEL`]. Older mods take the first
/// menu in bus order, so the host also moves its menu to the front ([`bus::Bus::promote_export`]).
pub(crate) fn host_of(exports: &[bus::ExportInfo]) -> Option<String> {
    let level = |module: &str| {
        exports
            .iter()
            .filter(|e| e.kind == bus::KIND_PAD_HOST && e.running && e.module == module && e.name == bus::PAD_HOST_NAME)
            .filter_map(|e| e.help.trim().parse::<u32>().ok())
            .max()
            .unwrap_or(0)
    };
    let menus = menus_of(exports);
    let best = menus.iter().map(|m| level(&m.module)).max()?;
    menus.into_iter().find(|m| level(&m.module) == best).map(|m| m.module)
}

/// What the host puts on the bus as the raw pad while a menu is up: the pad as GameInput and the
/// game's devices read it (what older mods' menus can't see, e.g. a native DualSense under LARP),
/// nothing while a key is down (a runtime's keyboard stand-in pad). Never what came from the bus.
pub(crate) fn relay_buttons(s: &Sources) -> u16 {
    if s.keyboard_busy {
        return 0;
    }
    [s.gameinput, s.device].into_iter().flatten().fold(0, |b, p| b | p.buttons)
}

/// A readable title from a mod's name: `viper-manual-transmission` -> `Manual Transmission`.
pub(crate) fn title_of(name: &str) -> String {
    let base = name.strip_prefix("viper_").or_else(|| name.strip_prefix("viper-")).unwrap_or(name);
    let mut out = String::new();
    for word in base.split(['_', '-', ' ']).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut cs = word.chars();
        if let Some(c) = cs.next() {
            out.extend(c.to_uppercase());
            out.push_str(cs.as_str());
        }
    }
    if out.is_empty() {
        name.into()
    } else {
        out
    }
}

/// Asks mod `module` to open its menu `action` (a bus call of kind [`bus::KIND_MENU`]).
fn ask_open(b: &bus::Bus, module: &str, action: &str, now: u64) -> bool {
    let Some(entry) = b.entry(module, now) else { return false };
    let mut out = [0u8; 16];
    let mut n = 0usize;
    // SAFETY: a running mod's registered call entry; the buffers outlive the call.
    let code = unsafe {
        entry(bus::KIND_MENU as u32, action.as_ptr(), action.len(), [].as_ptr(), 0, out.as_mut_ptr(), out.len(), &mut n)
    };
    code == bus::CALL_OK
}

/// The page id of the picker.
const PICKER_PAGE: u32 = 0x5049_434B;

/// The "VIper Mods" picker: one row per mod menu.
struct Picker {
    entries: Vec<Entry>,
    /// This mod's bus name: picking it opens its own first menu.
    me: String,
}

impl MenuHandler for Picker {
    fn open(&mut self, _: &Game<'_>) -> Result<Page> {
        let rows = self.entries.iter().map(|e| Row::submenu(e.title.clone())).collect();
        Ok(Page::new(PICKER_PAGE, "VIper Mods", rows))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        let Event::Selected { row, .. } = event else { return Ok(()) };
        let Some(e) = self.entries.get(row) else { return Ok(()) };
        menu.close();
        if e.module == self.me {
            g.state.borrow_mut().menu_request = true;
            return Ok(());
        }
        let s = g.state.borrow();
        if !s.events.bus.as_ref().is_some_and(|b| ask_open(b, &e.module, &e.action, g.now)) {
            crate::log!("pad menu: {} didn't open its menu", e.module);
        }
        Ok(())
    }
}

/// The picker for `entries` (sorted by title), hosted by mod `me`.
pub(crate) fn picker(mut entries: Vec<Entry>, me: &str) -> Box<dyn MenuHandler> {
    entries.sort_by_key(|e| e.title.to_lowercase());
    Box::new(Picker { entries, me: me.into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn titles_from_mod_names() {
        assert_eq!(title_of("viper-manual-transmission"), "Manual Transmission");
        assert_eq!(title_of("viper_no_hunger"), "No Hunger");
        assert_eq!(title_of("trainer"), "Trainer");
        assert_eq!(title_of("viper_"), "viper_");
    }

    #[test]
    fn chord_fires_once_per_hold() {
        let mut c = Chord::default();
        assert!(!c.pressed(false));
        assert!(c.pressed(true));
        assert!(!c.pressed(true), "held: once");
        assert!(!c.pressed(false));
        assert!(c.pressed(true), "pressed again");
    }

    fn table(vks: &[u8]) -> KeyTable {
        let mut t = KeyTable([0u8; 256]);
        for &vk in vks {
            t.0[vk as usize] = 0x80; // down
        }
        t
    }

    #[test]
    fn a_dualsense_seen_only_by_the_game_still_drives_the_menu() {
        // LARP + native DualSense: no XInput pad, nothing on the bus, GameInput may be missing; the
        // game's own pad device has L3 + R3.
        let dev = PadState { buttons: CHORD, connected: true, ..Default::default() };
        let s = Sources { device: Some(dev), ..Default::default() };
        assert_eq!(s.pad().buttons & CHORD, CHORD);
        let s = Sources { gameinput: Some(PadState { buttons: pad::BTN_A, connected: true, ..Default::default() }), ..s };
        assert_eq!(s.pad().buttons, CHORD | pad::BTN_A, "both read, one pad");
    }

    #[test]
    fn keyboard_stand_in_pad_is_ignored_while_a_key_is_down() {
        // Backspace held: LARP's stand-in pad shows B on GameInput and on the game's device.
        let b = PadState { buttons: pad::BTN_B, connected: true, ..Default::default() };
        let s = Sources { gameinput: Some(b), device: Some(b), keyboard_busy: true, ..Default::default() };
        assert_eq!(s.pad().buttons, 0);
        // XInput / the bus still count (a real Xbox pad is never a key).
        let s = Sources { xinput_bus: b, ..s };
        assert_eq!(s.pad().buttons, pad::BTN_B);
    }

    #[test]
    fn source_line_names_every_source() {
        let s = Sources {
            device: Some(PadState { buttons: pad::BTN_A, connected: true, ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(
            s.describe("no GameInputCreate"),
            "pad sources: xinput/bus none, gameinput no GameInputCreate, game pad 0x1000, keyboard idle"
        );
        let s = Sources {
            xinput_bus: PadState { connected: true, ..Default::default() },
            gameinput: Some(PadState::default()),
            keyboard_busy: true,
            ..Default::default()
        };
        assert_eq!(s.describe("reading"), "pad sources: xinput/bus 0x0000, gameinput 0x0000, game pad none, keyboard busy");
    }

    #[test]
    fn menu_keys_hold_the_game_back_until_let_go() {
        let idle = PadState::default();
        assert!(!menu_input_held(&table(&[]), &[], &idle));
        for vk in [0x08u8, 0x1B, 0x0D, 0x25, 0x26, 0x27, 0x28] {
            assert!(menu_input_held(&table(&[vk]), &[], &idle), "vk {vk:#x}");
        }
        assert!(!menu_input_held(&table(&[b'W']), &[], &idle), "movement keys are not the menu's");
        assert!(menu_input_held(&table(&[0x75]), &[0x75], &idle), "the menu's own hotkey (F6)");
        let b = PadState { buttons: pad::BTN_B, connected: true, ..Default::default() };
        assert!(menu_input_held(&table(&[]), &[], &b));
        let x = PadState { buttons: pad::BTN_X, connected: true, ..Default::default() };
        assert!(!menu_input_held(&table(&[]), &[], &x));
    }

    fn ex(module: &str, kind: u8, name: &str, help: &str) -> bus::ExportInfo {
        bus::ExportInfo { module: module.into(), kind, name: name.into(), help: help.into(), running: true }
    }

    #[test]
    fn the_newest_mod_hosts_the_chord_whatever_the_bus_order() {
        // An older mod (no level, can't see a DualSense under LARP) registered first.
        let mut all = vec![
            ex("viper_old", bus::KIND_MENU, "menu", "Old"),
            ex("viper_pre_pad", bus::KIND_EXPORT, "x", ""),
            ex("viper_new", bus::KIND_MENU, "menu", "New"),
            ex("viper_new", bus::KIND_PAD_HOST, bus::PAD_HOST_NAME, "1"),
            ex("viper_new2", bus::KIND_MENU, "menu", "New 2"),
            ex("viper_new2", bus::KIND_PAD_HOST, bus::PAD_HOST_NAME, "1"),
        ];
        assert_eq!(host_of(&all).as_deref(), Some("viper_new"), "first of the highest level");
        assert_eq!(menus_of(&all).len(), 3, "every menu listed, older ones too; pre-pad mods not");
        // Only older mods: the first in bus order, as they elect it themselves.
        all.retain(|e| !e.module.starts_with("viper_new"));
        assert_eq!(host_of(&all).as_deref(), Some("viper_old"));
        // A level without a menu hosts nothing; a stopped mod doesn't count.
        let all = vec![
            ex("viper_tool", bus::KIND_PAD_HOST, bus::PAD_HOST_NAME, "1"),
            bus::ExportInfo { running: false, ..ex("viper_gone", bus::KIND_MENU, "menu", "Gone") },
        ];
        assert_eq!(host_of(&all), None);
        // A future level wins over ours.
        let all = vec![
            ex("viper_new", bus::KIND_MENU, "menu", "New"),
            ex("viper_new", bus::KIND_PAD_HOST, bus::PAD_HOST_NAME, "1"),
            ex("viper_next", bus::KIND_MENU, "menu", "Next"),
            ex("viper_next", bus::KIND_PAD_HOST, bus::PAD_HOST_NAME, "2"),
        ];
        assert_eq!(host_of(&all).as_deref(), Some("viper_next"));
    }

    #[test]
    fn the_relay_carries_only_what_older_mods_cant_read() {
        let dev = PadState { buttons: pad::BTN_DPAD_UP, connected: true, ..Default::default() };
        let gi = PadState { buttons: pad::BTN_A, connected: true, ..Default::default() };
        let from_bus = PadState { buttons: pad::BTN_B, connected: true, ..Default::default() };
        let s = Sources { xinput_bus: from_bus, gameinput: Some(gi), device: Some(dev), keyboard_busy: false };
        assert_eq!(relay_buttons(&s), pad::BTN_DPAD_UP | pad::BTN_A, "never echoes the bus back");
        assert_eq!(relay_buttons(&Sources { keyboard_busy: true, ..s }), 0, "a key's stand-in pad isn't relayed");
        assert_eq!(relay_buttons(&Sources::default()), 0);
    }

    #[test]
    fn one_pad_read_two_ways_counts_once() {
        let x = PadState { buttons: pad::BTN_A, left_stick_y: 9000, connected: true, ..Default::default() };
        let g = PadState { buttons: pad::BTN_A | pad::BTN_DPAD_DOWN, left_stick_y: -20000, connected: true, ..Default::default() };
        let c = combine(x, g);
        assert_eq!(c.buttons, pad::BTN_A | pad::BTN_DPAD_DOWN);
        assert_eq!(c.left_stick_y, -20000, "the stronger stick");
        assert!(!combine(PadState::default(), PadState::default()).connected);
    }
}
