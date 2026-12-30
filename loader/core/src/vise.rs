//! In-process VISE (VI Script Extender) bootstrap, external-VISE detection, and live hot-reload.
//!
//! - Detects any pre-existing external VISE in this process (e.g., VODKA's `xinput1_4.dll` proxy +
//!   `vise_core.dll`) and yields cleanly so two `vise_core.dll` instances never fight over
//!   `scrThread_interp` (`0x03DE2550`).
//! - Otherwise, when `<home>\vise\.viper-boot` is present, loads `<home>\vise\vise_core.dll` via
//!   `LoadLibraryExW` and calls `vise_core_bootstrap("<home>\\vise")`.
//! - Exposes [`apply_changes`] for `hot::on_apply_changes_ext` (in-game "Apply Changes" IPC):
//!   lazily boots built-in VISE mid-session if a player installs their first VISE mod in-game, or
//!   triggers `vise_core_reload_plugin(NULL)` on an already-loaded VISE core.

use alloc::format;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

type H = *mut c_void;

const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetFileAttributesW(name: *const u16) -> u32;
    fn GetModuleHandleW(name: *const u16) -> H;
    fn GetProcAddress(module: H, name: *const u8) -> usize;
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> usize;
    fn FreeLibrary(module: usize) -> i32;
    fn GetLastError() -> u32;
}

const STATE_NONE: u8 = 0;
const STATE_DISABLED: u8 = 1;
const STATE_BUILTIN: u8 = 2;
const STATE_EXTERNAL: u8 = 3;
const STATE_FAILED: u8 = 4;
const STATE_PENDING: u8 = 5;

/// How long after the runtime binds the game's imports we wait before booting built-in
/// `vise_core.dll`, giving external VISE loaders (e.g. VODKA's other `mods/*.dll` or an external
/// injector / proxy worker thread) time to finish loading first.
pub const SETTLE_AFTER_BOUND_MS: u64 = 1_500;
/// Maximum time to wait for `slot_is_bound` before booting built-in `vise_core.dll` anyway
/// (guards against runtimes that don't flip the tracked import slot).
pub const MAX_WAIT_UNBOUND_MS: u64 = 5_000;

/// Decision returned by [`DeferredViseBoot::poll`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeferredViseDecision {
    /// No deferred boot is pending (already settled or not requested).
    Done,
    /// Keep waiting for imports to bind and the settle window to elapse.
    Wait,
    /// External VISE appeared during the settle window — yield and never boot built-in VISE.
    YieldExternal,
    /// Settle window elapsed with no external VISE detected — safe to boot built-in VISE now.
    BootBuiltin,
}

/// Race-free state machine that defers booting built-in `<home>\vise\vise_core.dll` until after
/// the runtime binds the game's imports and a short settle window elapses without an external VISE
/// appearing in the process.
#[derive(Clone, Copy, Debug)]
pub struct DeferredViseBoot {
    pending: bool,
    first_poll_ms: Option<u64>,
    bound_at_ms: Option<u64>,
}

impl DeferredViseBoot {
    pub const fn new(pending: bool) -> Self {
        Self {
            pending,
            first_poll_ms: None,
            bound_at_ms: None,
        }
    }

    pub const fn is_pending(&self) -> bool {
        self.pending
    }

    pub fn poll(
        &mut self,
        now_ms: u64,
        imports_bound: bool,
        external_detected: bool,
    ) -> DeferredViseDecision {
        if !self.pending {
            return DeferredViseDecision::Done;
        }
        if external_detected {
            self.pending = false;
            return DeferredViseDecision::YieldExternal;
        }
        let first = *self.first_poll_ms.get_or_insert(now_ms);
        if imports_bound {
            let bound_at = *self.bound_at_ms.get_or_insert(now_ms);
            if now_ms.saturating_sub(bound_at) >= SETTLE_AFTER_BOUND_MS {
                self.pending = false;
                return DeferredViseDecision::BootBuiltin;
            }
        } else if now_ms.saturating_sub(first) >= MAX_WAIT_UNBOUND_MS {
            self.pending = false;
            return DeferredViseDecision::BootBuiltin;
        }
        DeferredViseDecision::Wait
    }
}

static VISE_STATE: AtomicU8 = AtomicU8::new(STATE_NONE);
static BUILTIN_MODULE: AtomicUsize = AtomicUsize::new(0);

type ViseCoreBootstrapFn = unsafe extern "C" fn(*const u16) -> i32;
type ViseCoreReloadPluginFn = unsafe extern "C" fn(*const u8) -> i32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// Marks external VISE as active (e.g. when detected during the post-bind settle window).
pub fn mark_external() {
    VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
}

/// Returns the current VISE state string for `StatusFile.vise_state`.
#[allow(dead_code)]
pub fn state_str() -> &'static str {
    match VISE_STATE.load(Ordering::Acquire) {
        STATE_BUILTIN => "builtin",
        STATE_EXTERNAL => "external",
        STATE_FAILED => "failed",
        STATE_PENDING => "pending",
        _ => "disabled",
    }
}

/// Whether `<home>\vise\.viper-boot` exists (written by `viper-patch::vise::refresh_boot_marker`).
pub fn boot_marker_present(home: &str) -> bool {
    let p = wide(&format!("{home}\\vise\\.viper-boot"));
    unsafe { GetFileAttributesW(p.as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

/// Whether an external VISE (not booted by VIper) is already present in this process:
/// - any known VISE core/loader module is already loaded in this process (in-process PEB check,
///   zero disk probing so deselected external VISE files on disk never cause false positives), or
/// - a loaded proxy DLL (`xinput1_4.dll`, `dinput8.dll`, `version.dll`, `winmm.dll`) exports
///   VISE's proxy/bootstrap API without VIper's own `viper_xinput_get_suppress_mask`.
pub fn detect_external_vise() -> bool {
    if BUILTIN_MODULE.load(Ordering::Acquire) != 0 {
        return false;
    }
    for module_name in ["vise_core.dll", "vise.dll", "vise_loader.dll", "vise_asi.dll"] {
        let w = wide(module_name);
        if unsafe { !GetModuleHandleW(w.as_ptr()).is_null() } {
            return true;
        }
    }
    for proxy_name in ["xinput1_4.dll", "dinput8.dll", "version.dll", "winmm.dll"] {
        let w = wide(proxy_name);
        let h = unsafe { GetModuleHandleW(w.as_ptr()) };
        if !h.is_null() {
            let has_viper =
                unsafe { GetProcAddress(h, b"viper_xinput_get_suppress_mask\0".as_ptr()) } != 0;
            if has_viper {
                continue;
            }
            let has_vise =
                unsafe { GetProcAddress(h, b"vise_xinput_get_suppress_mask\0".as_ptr()) } != 0
                    || unsafe { GetProcAddress(h, b"vise_core_bootstrap\0".as_ptr()) } != 0
                    || unsafe { GetProcAddress(h, b"vise_core_reload_plugin\0".as_ptr()) } != 0;
            if has_vise {
                return true;
            }
        }
    }
    false
}

/// Early probe called when the game image is verified (before imports bind).
/// Returns `(initial_vise_state, defer_builtin_boot)`:
/// - `("external", false)` if external VISE is already loaded,
/// - `("disabled", false)` if `<home>\vise\.viper-boot` is not present,
/// - `("pending", true)` to defer booting built-in `vise_core.dll` until after imports bind +
///   [`SETTLE_AFTER_BOUND_MS`] so an external VISE loaded after `viper_asi.dll` always wins cleanly.
pub fn probe_on_start(home: &str) -> (&'static str, bool) {
    if detect_external_vise() {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        crate::log("vise: external VISE detected - built-in VISE disabled");
        return ("external", false);
    }
    if !boot_marker_present(home) {
        VISE_STATE.store(STATE_DISABLED, Ordering::Release);
        return ("disabled", false);
    }
    VISE_STATE.store(STATE_PENDING, Ordering::Release);
    ("pending", true)
}

/// Boots built-in `<home>\vise\vise_core.dll` if not already loaded.
fn boot_builtin(home: &str) -> Result<(), u32> {
    if BUILTIN_MODULE.load(Ordering::Acquire) != 0 {
        return Ok(());
    }
    let root = format!("{home}\\vise");
    let dll = format!("{root}\\vise_core.dll");
    let dll_w = wide(&dll);
    if unsafe { GetFileAttributesW(dll_w.as_ptr()) } == INVALID_FILE_ATTRIBUTES {
        return Err(2); // ERROR_FILE_NOT_FOUND
    }
    let h = unsafe {
        LoadLibraryExW(
            dll_w.as_ptr(),
            core::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if h == 0 {
        return Err(unsafe { GetLastError() });
    }
    let sym = unsafe { GetProcAddress(h as H, b"vise_core_bootstrap\0".as_ptr()) };
    if sym == 0 {
        unsafe { FreeLibrary(h) };
        return Err(127); // ERROR_PROC_NOT_FOUND
    }
    let root_w = wide(&root);
    // SAFETY: `vise_core_bootstrap` is VISE's documented C ABI entry point (`int (*)(const wchar_t*)`).
    let bootstrap: ViseCoreBootstrapFn = unsafe { core::mem::transmute(sym) };
    let ok = unsafe { bootstrap(root_w.as_ptr()) };
    if ok == 0 {
        unsafe { FreeLibrary(h) };
        return Err(1);
    }
    BUILTIN_MODULE.store(h, Ordering::Release);
    VISE_STATE.store(STATE_BUILTIN, Ordering::Release);
    Ok(())
}

/// Called once when the supported game image is verified in this process.
/// Returns the resulting `vise_state` (`"external"`, `"builtin"`, `"disabled"`, or `"failed"`).
pub fn maybe_boot_on_start(home: &str) -> &'static str {
    if detect_external_vise() {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        crate::log("vise: external VISE detected - built-in VISE disabled");
        return "external";
    }
    if !boot_marker_present(home) {
        VISE_STATE.store(STATE_DISABLED, Ordering::Release);
        return "disabled";
    }
    match boot_builtin(home) {
        Ok(()) => {
            crate::log(&format!("vise: built-in VISE bootstrapped from {home}\\vise"));
            "builtin"
        }
        Err(err) => {
            VISE_STATE.store(STATE_FAILED, Ordering::Release);
            crate::log(&format!(
                "vise: built-in VISE failed to start from {home}\\vise (error {err})"
            ));
            "failed"
        }
    }
}

/// Outcome of [`apply_changes`] (used by the in-game "Apply Changes" hot-reload IPC seam).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ApplyOutcome {
    /// No VISE action needed.
    NoOp,
    /// Built-in VISE was lazily booted mid-session.
    BootedBuiltin,
    /// Already-running built-in VISE was asked to reload eligible plugins.
    ReloadedBuiltin,
    /// External VISE (e.g. VODKA) was asked to reload eligible plugins.
    ReloadedExternal,
    /// Built-in VISE failed to boot.
    Failed(u32),
}

/// Triggers live VISE hot-reload (or lazy mid-session bootstrap) when the player clicks
/// "Apply Changes" in the in-game VIper overlay.
#[allow(dead_code)]
pub fn apply_changes(home: &str) -> ApplyOutcome {
    if detect_external_vise() {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        let core_name = wide("vise_core.dll");
        let h = unsafe { GetModuleHandleW(core_name.as_ptr()) } as usize;
        if h != 0 && trigger_reload(h) {
            crate::log("vise: queued plugin reload on external VISE");
            return ApplyOutcome::ReloadedExternal;
        }
        return ApplyOutcome::NoOp;
    }
    let builtin = BUILTIN_MODULE.load(Ordering::Acquire);
    if builtin != 0 {
        if trigger_reload(builtin) {
            crate::log("vise: queued plugin reload on built-in VISE");
            return ApplyOutcome::ReloadedBuiltin;
        }
        return ApplyOutcome::NoOp;
    }
    if boot_marker_present(home) {
        return match boot_builtin(home) {
            Ok(()) => {
                crate::log(&format!("vise: lazily bootstrapped built-in VISE from {home}\\vise"));
                ApplyOutcome::BootedBuiltin
            }
            Err(e) => {
                VISE_STATE.store(STATE_FAILED, Ordering::Release);
                crate::log(&format!("vise: lazy bootstrap failed (error {e})"));
                ApplyOutcome::Failed(e)
            }
        };
    }
    ApplyOutcome::NoOp
}

fn trigger_reload(module: usize) -> bool {
    let sym = unsafe { GetProcAddress(module as H, b"vise_core_reload_plugin\0".as_ptr()) };
    if sym == 0 {
        return false;
    }
    // SAFETY: `vise_core_reload_plugin(NULL)` queues a reload of all reloadable plugins.
    let reload_fn: ViseCoreReloadPluginFn = unsafe { core::mem::transmute(sym) };
    unsafe { reload_fn(core::ptr::null()) != 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_vise_boot_yields_when_external_vise_loads_after_imports_bind() {
        // Replays draythianna.com's vodka-continued.exe timeline:
        // +338 ms game found (imports unbound), +577 ms imports bind, +700 ms external VISE loads.
        let mut d = DeferredViseBoot::new(true);
        assert_eq!(d.poll(338, false, false), DeferredViseDecision::Wait);
        assert_eq!(d.poll(577, true, false), DeferredViseDecision::Wait);
        assert_eq!(d.poll(700, true, true), DeferredViseDecision::YieldExternal);
        assert!(!d.is_pending());
        assert_eq!(d.poll(3000, true, false), DeferredViseDecision::Done);
    }

    #[test]
    fn deferred_vise_boot_boots_builtin_after_settle_window_when_no_external_vise() {
        let mut d = DeferredViseBoot::new(true);
        assert_eq!(d.poll(338, false, false), DeferredViseDecision::Wait);
        assert_eq!(d.poll(577, true, false), DeferredViseDecision::Wait);
        assert_eq!(
            d.poll(577 + SETTLE_AFTER_BOUND_MS - 1, true, false),
            DeferredViseDecision::Wait
        );
        assert_eq!(
            d.poll(577 + SETTLE_AFTER_BOUND_MS, true, false),
            DeferredViseDecision::BootBuiltin
        );
        assert!(!d.is_pending());
        assert_eq!(d.poll(5000, true, false), DeferredViseDecision::Done);
    }

    #[test]
    fn deferred_vise_boot_falls_back_if_imports_never_report_bound() {
        let mut d = DeferredViseBoot::new(true);
        assert_eq!(d.poll(100, false, false), DeferredViseDecision::Wait);
        assert_eq!(
            d.poll(100 + MAX_WAIT_UNBOUND_MS - 1, false, false),
            DeferredViseDecision::Wait
        );
        assert_eq!(
            d.poll(100 + MAX_WAIT_UNBOUND_MS, false, false),
            DeferredViseDecision::BootBuiltin
        );
        assert!(!d.is_pending());
    }
}
