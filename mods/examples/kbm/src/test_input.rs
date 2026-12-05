//! Test-only injected keyboard and mouse state for the K&M mod, for a game whose window never has
//! the focus (the headless test farm). Off unless `VIPER_KBM_TEST_INPUT=1` (or the mod setting
//! `test_input = true`); with it off the mod never creates the block and reads only the real
//! keyboard, as before.
//!
//! With it on, the K&M mod owns one [`Block`] and publishes its address in the process environment
//! variable [`ENV`]. A test driver in the same process (debugctl's `kbm` command) finds it with
//! [`find`] and posts held keys with [`Block::post`]. The mod takes them on its next pad tick, holds
//! them for the posted time (its own clock: the driver's never matters), and ORs them into what it
//! read from the real keyboard, so they go through exactly the path a real key press takes
//! (`evaluate_with`, then the pad button / trigger / stick / action hooks). Every tick it writes
//! back what it decided (context, actions, pad buttons, triggers, stick), which the driver reports.
//!
//! This file is the whole ABI: debugctl includes it with `#[path]`, so both sides share one layout.

#![allow(dead_code)]

use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};

/// The environment variable holding the block's address (`0x...`).
pub const ENV: &str = "VIPER_KBM_TEST_BLOCK";
/// The switch that turns the hook on (`1` / `true`).
pub const SWITCH_ENV: &str = "VIPER_KBM_TEST_INPUT";
pub const MAGIC: u64 = u64::from_le_bytes(*b"VKBMTST1");
/// Longest hold a driver may post.
pub const MAX_HOLD_MS: u32 = 30_000;

/// Output `flags` bits.
pub const F_RIGHT_TRIGGER: u32 = 1;
pub const F_LEFT_TRIGGER: u32 = 2;
pub const F_STICK_Y: u32 = 4;
pub const F_GAMEPLAY: u32 = 8;
pub const F_FOCUSED: u32 = 16;
pub const F_INJECTED: u32 = 32;

#[repr(C)]
pub struct Block {
    pub magic: u64,
    pub size: u32,
    _r0: u32,
    // --- written by the driver ---
    /// Virtual-key bitmap of the keys to hold (bit `vk & 63` of word `vk >> 6`).
    pub keys: [AtomicU64; 4],
    /// How long the mod holds `keys` from the tick that takes them.
    pub hold_ms: AtomicU32,
    /// Wheel detents to add (+up, -down), taken with the keys.
    pub wheel: AtomicI32,
    /// Bumped after every post; the mod takes a post when it sees a new value.
    pub seq: AtomicU32,
    _r1: u32,
    // --- written by the mod on every pad tick ---
    pub ticks: AtomicU64,
    /// `SemAction` bits of the tick.
    pub actions: AtomicU64,
    /// The play context (`encode_ctx`).
    pub ctx: AtomicU32,
    /// GameInput pad button bits the mod drove.
    pub pad_buttons: AtomicU32,
    /// `F_*` bits.
    pub flags: AtomicU32,
    /// Left stick x and y (`f32` bits; y +1 forward).
    pub stick_x: AtomicU32,
    pub stick_y: AtomicU32,
    /// The `seq` the mod last took.
    pub taken_seq: AtomicU32,
    /// Virtual-key bitmap the mod used on its last tick (real and injected).
    pub seen_keys: [AtomicU64; 4],
}

impl Block {
    pub const fn new() -> Self {
        Self {
            magic: MAGIC,
            size: core::mem::size_of::<Self>() as u32,
            _r0: 0,
            keys: [const { AtomicU64::new(0) }; 4],
            hold_ms: AtomicU32::new(0),
            wheel: AtomicI32::new(0),
            seq: AtomicU32::new(0),
            _r1: 0,
            ticks: AtomicU64::new(0),
            actions: AtomicU64::new(0),
            ctx: AtomicU32::new(0),
            pad_buttons: AtomicU32::new(0),
            flags: AtomicU32::new(0),
            stick_x: AtomicU32::new(0),
            stick_y: AtomicU32::new(0),
            taken_seq: AtomicU32::new(0),
            seen_keys: [const { AtomicU64::new(0) }; 4],
        }
    }

    /// Driver side: hold `keys` (a VK bitmap; all zero releases) for `hold_ms`, plus `wheel` detents.
    pub fn post(&self, keys: [u64; 4], hold_ms: u32, wheel: i32) -> u32 {
        for (slot, k) in self.keys.iter().zip(keys) {
            slot.store(k, Ordering::Relaxed);
        }
        self.hold_ms.store(hold_ms.min(MAX_HOLD_MS), Ordering::Relaxed);
        self.wheel.store(wheel, Ordering::Relaxed);
        self.seq.fetch_add(1, Ordering::Release).wrapping_add(1)
    }

    /// Mod side: a new post since `last_seq`, as `(seq, keys, hold_ms, wheel)`.
    pub fn take(&self, last_seq: u32) -> Option<(u32, [u64; 4], u32, i32)> {
        let seq = self.seq.load(Ordering::Acquire);
        if seq == last_seq {
            return None;
        }
        let keys = [0, 1, 2, 3].map(|i| self.keys[i].load(Ordering::Relaxed));
        let hold = self.hold_ms.load(Ordering::Relaxed).min(MAX_HOLD_MS);
        let wheel = self.wheel.load(Ordering::Relaxed);
        self.taken_seq.store(seq, Ordering::Relaxed);
        Some((seq, keys, hold, wheel))
    }
}

/// Whether the switch environment variable turns the hook on.
pub fn switch_on() -> bool {
    viper::host::env_var(SWITCH_ENV).is_some_and(|v| {
        let t = v.trim();
        t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("on")
    })
}

/// Mod side: publishes `block`'s address in [`ENV`]. False when `SetEnvironmentVariableW` can't
/// be resolved (then no driver can find the block).
pub fn publish(block: &'static Block) -> bool {
    use alloc::format;
    use alloc::vec::Vec;
    // SAFETY: resolving a kernel export by name in our own process.
    let f = unsafe {
        viper::host::resolve_proc("kernelbase.dll", "SetEnvironmentVariableW")
            .or_else(|| viper::host::resolve_proc("kernel32.dll", "SetEnvironmentVariableW"))
    };
    let Some(f) = f else { return false };
    let set: unsafe extern "system" fn(*const u16, *const u16) -> i32 = unsafe { core::mem::transmute(f) };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(core::iter::once(0)).collect() };
    let name = wide(ENV);
    let value = wide(&format!("{:#x}", block as *const Block as usize));
    // SAFETY: NUL-terminated UTF-16 strings that outlive the call.
    unsafe { set(name.as_ptr(), value.as_ptr()) != 0 }
}

/// Driver side: the block the K&M mod published, if it did (its magic and size checked).
pub fn find() -> Option<&'static Block> {
    let v = viper::host::env_var(ENV)?;
    let addr = usize::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok()?;
    if addr == 0 || addr % core::mem::align_of::<Block>() != 0 {
        return None;
    }
    // SAFETY: the address was published by the K&M mod in this process: a static that lives as long
    // as the process (the K&M mod is never unloaded). Magic and size are checked before any use.
    let b = unsafe { &*(addr as *const Block) };
    (b.magic == MAGIC && b.size == core::mem::size_of::<Block>() as u32).then_some(b)
}

/// A VK bitmap with `vk` set.
pub fn set_vk(bits: &mut [u64; 4], vk: u8) {
    bits[(vk >> 6) as usize] |= 1u64 << (vk & 63);
}

/// `SemAction` names by bit (kbm.rs; a unit test there keeps the two in step).
pub const ACTION_NAMES: [&str; 57] = [
    "Attack", "Aim", "MeleeAttack", "MeleeBlock", "MeleeGrapple", "InteractLockon", "AccurateAim",
    "SwitchShoulder", "QuickSwapWeapon", "SniperZoomIn", "SniperZoomOut", "SelectNextWeapon",
    "SelectPrevWeapon", "Jump", "Sprint", "Duck", "Dive", "Cover", "OpenWheelMenu", "LookBehind",
    "Context", "Enter", "Pickup", "ParachuteDeploy", "ParachuteDetach", "ParachuteBrakeLeft",
    "ParachuteBrakeRight", "VehAccelerate", "VehBrake", "VehHandbrake", "VehExit", "VehAim",
    "VehAttack", "VehAttack2", "VehHorn", "VehHeadlight", "VehDuck", "VehLookBehind",
    "VehIndicatorLeft", "VehIndicatorRight", "VehPushbikeSprint", "VehPushbikeFrontBrake", "Map",
    "Phone", "RadioWheel", "HudSpecial", "Detonate", "PartnerMenu", "FrontendPause",
    "FrontendAccept", "FrontendCancel", "FrontendUp", "FrontendDown", "FrontendLeft",
    "FrontendRight", "GameMenuUp", "GameMenuDown",
];

/// GameInput pad button names by bit (kbm.rs `PAD_*`).
pub const PAD_NAMES: [&str; 14] =
    ["MENU", "VIEW", "A", "B", "X", "Y", "UP", "DOWN", "LEFT", "RIGHT", "LB", "RB", "LS", "RS"];

/// The play context code of `ctx` (low byte, `encode_ctx`).
pub fn ctx_name(code: u32) -> &'static str {
    match code & 0xFF {
        1 => "foot",
        2 => "foot_armed",
        3 => "foot_scoped",
        4 => "passenger",
        5 => "driver",
        _ => "menu",
    }
}
