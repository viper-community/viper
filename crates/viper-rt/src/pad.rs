//! Controller (gamepad) state reading, press detection, and navigation repeat.
//!
//! Reads physical XInput controllers directly via [`crate::win32::xinput_get_state`] (when the
//! game window has focus), and also merges recent raw real-controller button state published on
//! the shared VIper bus ([`crate::bus::recent_raw_pad_buttons`]) so native DualSense / GameInput
//! controllers work seamlessly even while game input is suppressed during an open mod menu.

use alloc::vec::Vec;
use core::sync::atomic::{AtomicU16, AtomicU64, Ordering};

use crate::keys::RELEASE_DEBOUNCE_MS;

/// Standard `XINPUT_GAMEPAD_*` button bitmasks.
pub const BTN_DPAD_UP: u16 = 0x0001;
pub const BTN_DPAD_DOWN: u16 = 0x0002;
pub const BTN_DPAD_LEFT: u16 = 0x0004;
pub const BTN_DPAD_RIGHT: u16 = 0x0008;
pub const BTN_START: u16 = 0x0010;
pub const BTN_BACK: u16 = 0x0020;
pub const BTN_LEFT_THUMB: u16 = 0x0040;
pub const BTN_RIGHT_THUMB: u16 = 0x0080;
pub const BTN_LB: u16 = 0x0100;
pub const BTN_RB: u16 = 0x0200;
pub const BTN_A: u16 = 0x1000;
pub const BTN_B: u16 = 0x2000;
pub const BTN_X: u16 = 0x4000;
pub const BTN_Y: u16 = 0x8000;

/// Left-stick threshold for directional menu navigation (~49% of full deflection),
/// high enough to completely ignore typical stick drift.
pub const STICK_NAV_DEADZONE: i16 = 16_000;

/// Delay (ms) before a held directional/page button starts auto-repeating in a menu.
pub const REPEAT_INITIAL_MS: u64 = 350;

/// Interval (ms) between auto-repeat events while a directional/page button is held.
pub const REPEAT_INTERVAL_MS: u64 = 90;

/// A logical controller button (Xbox naming; PlayStation equivalents: A=Cross, B=Circle,
/// X=Square, Y=Triangle, LB=L1, RB=R1, Start=Options, Back=Create/Share).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Start,
    Back,
    LeftThumb,
    RightThumb,
}

impl PadButton {
    /// Every button, in declaration order.
    pub const ALL: &'static [PadButton] = &[
        PadButton::Up,
        PadButton::Down,
        PadButton::Left,
        PadButton::Right,
        PadButton::A,
        PadButton::B,
        PadButton::X,
        PadButton::Y,
        PadButton::Lb,
        PadButton::Rb,
        PadButton::Start,
        PadButton::Back,
        PadButton::LeftThumb,
        PadButton::RightThumb,
    ];

    /// The `XINPUT_GAMEPAD_*` bitmask for this button.
    pub const fn bit(self) -> u16 {
        match self {
            PadButton::Up => BTN_DPAD_UP,
            PadButton::Down => BTN_DPAD_DOWN,
            PadButton::Left => BTN_DPAD_LEFT,
            PadButton::Right => BTN_DPAD_RIGHT,
            PadButton::A => BTN_A,
            PadButton::B => BTN_B,
            PadButton::X => BTN_X,
            PadButton::Y => BTN_Y,
            PadButton::Lb => BTN_LB,
            PadButton::Rb => BTN_RB,
            PadButton::Start => BTN_START,
            PadButton::Back => BTN_BACK,
            PadButton::LeftThumb => BTN_LEFT_THUMB,
            PadButton::RightThumb => BTN_RIGHT_THUMB,
        }
    }

    /// Whether holding this button should auto-repeat in menu navigation.
    pub const fn is_repeatable(self) -> bool {
        matches!(
            self,
            PadButton::Up
                | PadButton::Down
                | PadButton::Left
                | PadButton::Right
                | PadButton::Lb
                | PadButton::Rb
        )
    }
}

/// Snapshot of the player's controller state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadState {
    /// `XINPUT_GAMEPAD_*` button bitmask.
    pub buttons: u16,
    pub left_stick_x: i16,
    pub left_stick_y: i16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub connected: bool,
}

impl PadState {
    /// Whether the digital button bit alone is held (ignores left stick).
    pub const fn is_button_down(&self, button: PadButton) -> bool {
        self.buttons & button.bit() != 0
    }

    /// Whether `button` is active for menu navigation (directional buttons also accept left-stick
    /// deflection past [`STICK_NAV_DEADZONE`]).
    pub const fn is_down(&self, button: PadButton) -> bool {
        if self.is_button_down(button) {
            return true;
        }
        match button {
            PadButton::Up => self.left_stick_y > STICK_NAV_DEADZONE,
            PadButton::Down => self.left_stick_y < -STICK_NAV_DEADZONE,
            PadButton::Left => self.left_stick_x < -STICK_NAV_DEADZONE,
            PadButton::Right => self.left_stick_x > STICK_NAV_DEADZONE,
            _ => false,
        }
    }
}

/// Test-only injected controller buttons held down until a local timestamp, merged into
/// [`read_game_pad`]. Inert until [`inject_pad`] is called.
static INJECTED_BUTTONS: AtomicU16 = AtomicU16::new(0);
static INJECTED_UNTIL: AtomicU64 = AtomicU64::new(0);

/// Holds `buttons` (`BTN_*` bitmask) down until `until_ms` (`0` releases).
pub fn inject_pad(buttons: u16, until_ms: u64) {
    INJECTED_BUTTONS.store(buttons, Ordering::Relaxed);
    INJECTED_UNTIL.store(if buttons == 0 { 0 } else { until_ms }, Ordering::Release);
}

fn merge_injected(state: &mut PadState, now_ms: u64) {
    let until = INJECTED_UNTIL.load(Ordering::Acquire);
    if until == 0 || now_ms >= until {
        return;
    }
    let b = INJECTED_BUTTONS.load(Ordering::Relaxed);
    if b != 0 {
        state.buttons |= b;
        state.connected = true;
    }
}

#[inline]
fn stronger_axis(a: i16, b: i16) -> i16 {
    if b.unsigned_abs() > a.unsigned_abs() {
        b
    } else {
        a
    }
}

/// Reads the current controller state from connected XInput controllers (when the game window is
/// focused) and any fresh raw controller buttons published on the shared VIper bus (e.g. native
/// DualSense HID pads via `viper_kbm`).
pub fn read_game_pad(now_ms: u64) -> PadState {
    let mut out = PadState::default();
    if crate::win32::focused_window().is_some() {
        for user_index in 0..4u32 {
            if let Some(st) = crate::win32::xinput_get_state(user_index) {
                out.connected = true;
                out.buttons |= st.gamepad.buttons;
                out.left_stick_x = stronger_axis(out.left_stick_x, st.gamepad.thumb_lx);
                out.left_stick_y = stronger_axis(out.left_stick_y, st.gamepad.thumb_ly);
                out.left_trigger = out.left_trigger.max(st.gamepad.left_trigger);
                out.right_trigger = out.right_trigger.max(st.gamepad.right_trigger);
            }
        }
        if let Some(bus_buttons) = crate::bus::recent_raw_pad_buttons(now_ms) {
            if bus_buttons != 0 {
                out.connected = true;
                out.buttons |= bus_buttons;
            }
        }
    }
    merge_injected(&mut out, now_ms);
    out
}

/// Edge-triggered press detection + smooth hold-to-repeat for controller menu navigation.
#[derive(Clone, Debug, Default)]
pub struct PadPresses {
    /// `(button, next_repeat_ms)` for currently held buttons (`u64::MAX` = no repeat).
    held: Vec<(PadButton, u64)>,
    /// `(button, released_at_ms)` for recently released buttons (debounce).
    released: Vec<(PadButton, u64)>,
}

impl PadPresses {
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks every currently active button as already held (without auto-repeat), so opening a
    /// menu while a button is down does not immediately fire that button inside the menu.
    pub fn sync(&mut self, state: &PadState) {
        self.held = PadButton::ALL
            .iter()
            .copied()
            .filter(|&b| state.is_down(b))
            .map(|b| (b, u64::MAX))
            .collect();
        self.released.clear();
    }

    /// Returns the buttons newly pressed (or auto-repeating) at `now_ms`.
    pub fn poll(&mut self, state: &PadState, now_ms: u64) -> Vec<PadButton> {
        self.released
            .retain(|&(_, at)| now_ms.saturating_sub(at) < RELEASE_DEBOUNCE_MS);
        let mut fired = Vec::new();
        let mut next_held = Vec::new();
        for &b in PadButton::ALL {
            let down = state.is_down(b);
            let prev = self.held.iter().find(|&&(h, _)| h == b).map(|&(_, next)| next);
            match (down, prev) {
                (true, None) => {
                    if !self.released.iter().any(|&(r, _)| r == b) {
                        fired.push(b);
                        let repeat_at = if b.is_repeatable() {
                            now_ms.saturating_add(REPEAT_INITIAL_MS)
                        } else {
                            u64::MAX
                        };
                        next_held.push((b, repeat_at));
                    } else {
                        // Bounce within debounce window: stay held without firing again.
                        next_held.push((b, u64::MAX));
                    }
                }
                (true, Some(repeat_at)) => {
                    if b.is_repeatable() && now_ms >= repeat_at {
                        fired.push(b);
                        next_held.push((b, now_ms.saturating_add(REPEAT_INTERVAL_MS)));
                    } else {
                        next_held.push((b, repeat_at));
                    }
                }
                (false, Some(_)) => {
                    self.released.push((b, now_ms));
                }
                (false, None) => {}
            }
        }
        self.held = next_held;
        fired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_deadzone_and_dpad_navigation() {
        let mut st = PadState::default();
        assert!(!st.is_down(PadButton::Up));
        st.left_stick_y = STICK_NAV_DEADZONE;
        assert!(!st.is_down(PadButton::Up), "at deadzone boundary is not active");
        st.left_stick_y = STICK_NAV_DEADZONE + 1;
        assert!(st.is_down(PadButton::Up));
        st.left_stick_y = -(STICK_NAV_DEADZONE + 1);
        assert!(st.is_down(PadButton::Down));
        st.left_stick_x = -(STICK_NAV_DEADZONE + 1);
        assert!(st.is_down(PadButton::Left));
        st.left_stick_x = STICK_NAV_DEADZONE + 1;
        assert!(st.is_down(PadButton::Right));
        assert!(!st.is_button_down(PadButton::Right), "stick does not set digital button bit");
    }

    #[test]
    fn edge_trigger_debounce_and_auto_repeat() {
        let mut presses = PadPresses::new();
        let down = PadState { buttons: BTN_DPAD_DOWN, connected: true, ..Default::default() };
        let up_none = PadState { connected: true, ..Default::default() };

        assert_eq!(presses.poll(&down, 100), vec![PadButton::Down]);
        assert!(presses.poll(&down, 200).is_empty(), "held before initial repeat delay");
        assert!(presses.poll(&down, 100 + REPEAT_INITIAL_MS - 1).is_empty());
        assert_eq!(presses.poll(&down, 100 + REPEAT_INITIAL_MS), vec![PadButton::Down], "first repeat");
        assert!(presses.poll(&down, 100 + REPEAT_INITIAL_MS + REPEAT_INTERVAL_MS - 1).is_empty());
        assert_eq!(
            presses.poll(&down, 100 + REPEAT_INITIAL_MS + REPEAT_INTERVAL_MS),
            vec![PadButton::Down],
            "second repeat"
        );

        // Release and re-press within debounce window does not double-fire.
        assert!(presses.poll(&up_none, 1000).is_empty());
        assert!(presses.poll(&down, 1000 + RELEASE_DEBOUNCE_MS - 1).is_empty());
        assert!(presses.poll(&up_none, 1100).is_empty());
        assert_eq!(presses.poll(&down, 1100 + RELEASE_DEBOUNCE_MS), vec![PadButton::Down]);
    }

    #[test]
    fn non_repeatable_buttons_never_repeat() {
        let mut presses = PadPresses::new();
        let a = PadState { buttons: BTN_A | BTN_B, connected: true, ..Default::default() };
        assert_eq!(presses.poll(&a, 0), vec![PadButton::A, PadButton::B]);
        assert!(presses.poll(&a, 500).is_empty());
        assert!(presses.poll(&a, 5000).is_empty());
    }

    #[test]
    fn sync_suppresses_already_held_buttons() {
        let mut presses = PadPresses::new();
        let held = PadState { buttons: BTN_DPAD_UP | BTN_A, connected: true, ..Default::default() };
        presses.sync(&held);
        assert!(presses.poll(&held, 0).is_empty());
        assert!(presses.poll(&held, 1000).is_empty(), "synced held button never auto-repeats either");
        assert!(presses.poll(&PadState::default(), 1100).is_empty());
        assert_eq!(
            presses.poll(&held, 1100 + RELEASE_DEBOUNCE_MS),
            vec![PadButton::Up, PadButton::A]
        );
    }
}
