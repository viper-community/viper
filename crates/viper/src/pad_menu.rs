//! Mod menus with a controller, for every mod by default.
//!
//! - **Open:** hold both sticks in (L3 + R3). With one mod menu running it opens at once; with
//!   several, one mod (the first on the bus with a menu) shows a "VIper Mods" picker and the chosen
//!   mod opens its own menu. The same chord closes an open menu. `[viper] pad_menu = false` turns
//!   the chord off.
//! - **In a menu:** D-pad or left stick move, A / Cross selects, B / Circle goes back (closes on
//!   the first page), LB / RB (L1 / R1) page.
//!
//! The pad is read below the game's controls, so an open menu can keep the pad's game actions
//! disabled and still see every press: GameInput (where the game takes its pad from: Xbox pads,
//! a DualSense the runtime presents as a pad), XInput, and the raw state input mods publish on the
//! bus. They all describe the same physical pad, so they are combined, never counted twice.
//! GameInput presses are ignored while a key or mouse button is down, so a runtime that turns keys
//! into pad buttons never steers a menu through them.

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

/// The player's pad for the menus: XInput, the bus, and GameInput combined.
pub(crate) fn menu_pad(table: &KeyTable, now: u64) -> PadState {
    let s = pad::read_game_pad(now);
    if keyboard_busy(table) {
        return s;
    }
    match pad::read_gameinput() {
        Some(gi) => combine(s, gi.to_pad_state()),
        None => s,
    }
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

/// Every running mod menu on the bus, in bus order (the first one hosts the picker).
pub(crate) fn entries(b: &bus::Bus, now: u64) -> Vec<Entry> {
    b.exports(now)
        .into_iter()
        .filter(|e| e.kind == bus::KIND_MENU && e.running)
        .map(|e| Entry { module: e.module, action: e.name, title: e.help })
        .collect()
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
