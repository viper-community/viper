//! In-process VISE (VI Script Extender) bootstrap, external-VISE detection, and live hot-reload.
//!
//! - Detects any pre-existing OR on-disk external VISE in this process (e.g., VODKA's
//!   `xinput1_4.dll` proxy + `vise_core.dll`, Kelvaroq's `vise_kelvaroq_hook.dll`, or any second
//!   `vise_core.dll` outside `<home>\vise\`) by walking ALL loaded modules via the x64 PEB
//!   `InLoadOrderModuleList` (immune to `System32\xinput1_4.dll` `GetModuleHandleW` shadowing) AND
//!   checking `<runtime_dir>` on disk (eliminating async/late-load races before imports bind).
//! - If an external `vise_core.dll` still appears after built-in VISE booted (e.g. via an unknown
//!   late-loaded adapter), `check_late_external_and_yield` shuts down our built-in VISE cleanly so
//!   two `vise_core.dll` instances never fight over `scrThread_interp` or double-run mods.
//! - Otherwise, when `<home>\vise\.viper-boot` is present, loads `<home>\vise\vise_core.dll` via
//!   `LoadLibraryExW` and calls `vise_core_bootstrap("<home>\\vise")`.
//! - Exposes [`apply_changes`] for `hot::on_apply_changes_ext` (in-game "Apply Changes" IPC):
//!   fingerprints `<home>\vise\` so unrelated VIper `.dll` config changes never spuriously call
//!   `vise_core_reload_plugin(NULL)`, lazily boots built-in VISE mid-session if needed, or reloads
//!   the exact loaded VISE core handle when VISE files actually changed.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use viper_loader as vl;

type H = *mut c_void;

const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetFileAttributesW(name: *const u16) -> u32;
    fn LoadLibraryExW(name: *const u16, file: H, flags: u32) -> usize;
    fn FreeLibrary(module: usize) -> i32;
    fn GetLastError() -> u32;
}

#[inline]
unsafe fn get_proc(module: H, name: *const u8) -> usize {
    crate::GetProcAddress(module, name) as usize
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
static LAST_VISE_FINGERPRINT: AtomicU64 = AtomicU64::new(0);
static RUNTIME_EXE_LOCK: AtomicBool = AtomicBool::new(false);
static mut RUNTIME_EXE: Option<String> = None;

type ViseCoreBootstrapFn = unsafe extern "C" fn(*const u16) -> i32;
type ViseCoreShutdownFn = unsafe extern "C" fn();
type ViseCoreReloadPluginFn = unsafe extern "C" fn(*const u8) -> i32;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

/// Marks external VISE as active (e.g. when detected during the post-bind settle window).
pub fn mark_external() {
    VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
}

fn is_regular_file(path: &str) -> bool {
    let attr = unsafe { GetFileAttributesW(wide(path).as_ptr()) };
    attr != INVALID_FILE_ATTRIBUTES && (attr & FILE_ATTRIBUTE_DIRECTORY) == 0
}

fn set_runtime_exe(runtime_exe: &str) {
    while RUNTIME_EXE_LOCK.swap(true, Ordering::Acquire) {
        core::hint::spin_loop();
    }
    // SAFETY: guarded by `RUNTIME_EXE_LOCK`.
    unsafe {
        RUNTIME_EXE = Some(String::from(runtime_exe));
    }
    RUNTIME_EXE_LOCK.store(false, Ordering::Release);
}

fn get_runtime_exe() -> String {
    while RUNTIME_EXE_LOCK.swap(true, Ordering::Acquire) {
        core::hint::spin_loop();
    }
    // SAFETY: guarded by `RUNTIME_EXE_LOCK`.
    let out = unsafe { (*core::ptr::addr_of!(RUNTIME_EXE)).clone().unwrap_or_default() };
    RUNTIME_EXE_LOCK.store(false, Ordering::Release);
    out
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
    is_regular_file(&format!("{home}\\vise\\.viper-boot"))
}

// ---- PEB module enumeration (full path + base name) --------------------------------------------

struct LoadedModule {
    base: usize,
    base_name: String,
    full_name: String,
}

#[repr(C)]
struct UnicodeString {
    len: u16,
    max_len: u16,
    buf: *const u16,
}

#[repr(C)]
struct ListEntry {
    flink: *const ListEntry,
    blink: *const ListEntry,
}

#[repr(C)]
struct LdrDataTableEntry {
    in_load_order: ListEntry,
    in_mem_order: ListEntry,
    in_init_order: ListEntry,
    dll_base: usize,
    entry_point: usize,
    size_of_image: u32,
    _pad: u32,
    full_dll_name: UnicodeString,
    base_dll_name: UnicodeString,
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn enumerate_loaded_modules() -> Vec<LoadedModule> {
    let mut out = Vec::new();
    unsafe {
        let peb: usize;
        core::arch::asm!("mov {}, gs:[0x60]", out(reg) peb, options(nomem, nostack, preserves_flags));
        if peb == 0 {
            return out;
        }
        let ldr = *((peb + 0x18) as *const usize);
        if ldr == 0 {
            return out;
        }
        let head = (ldr + 0x10) as *const ListEntry;
        let mut cur = (*head).flink;
        let mut guard = 0usize;
        while !cur.is_null() && cur != head && guard < 512 {
            guard += 1;
            let ent = cur as *const LdrDataTableEntry;
            let base = (*ent).dll_base;
            let size = (*ent).size_of_image as usize;
            let bname = &(*ent).base_dll_name;
            let fname = &(*ent).full_dll_name;
            if base != 0 && size >= 0x1000 && !bname.buf.is_null() && bname.len > 0 {
                let bcount = (bname.len as usize / 2).min(260);
                let base_name =
                    String::from_utf16_lossy(core::slice::from_raw_parts(bname.buf, bcount));
                let full_name = if !fname.buf.is_null() && fname.len > 0 {
                    let fcount = (fname.len as usize / 2).min(1024);
                    String::from_utf16_lossy(core::slice::from_raw_parts(fname.buf, fcount))
                } else {
                    String::new()
                };
                out.push(LoadedModule {
                    base,
                    base_name,
                    full_name,
                });
            }
            cur = (*cur).flink;
        }
    }
    out
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn enumerate_loaded_modules() -> Vec<LoadedModule> {
    Vec::new()
}

/// Finds the module handle of an external (non-VIper-built-in) `vise_core.dll` already loaded in
/// this process. Works even when `BUILTIN_MODULE != 0` by comparing full paths and handles.
fn find_external_core_handle(home: &str) -> Option<usize> {
    let builtin_handle = BUILTIN_MODULE.load(Ordering::Acquire);
    let builtin_core = format!("{home}\\vise\\vise_core.dll");
    for m in enumerate_loaded_modules() {
        if m.base == builtin_handle {
            continue;
        }
        if !m.full_name.is_empty() && vl::same_win_path(&m.full_name, &builtin_core) {
            continue;
        }
        if m.base_name.eq_ignore_ascii_case("vise_core.dll") {
            return Some(m.base);
        }
        // Any other VISE core DLL exporting `vise_core_bootstrap` outside `<home>\vise\`.
        if m.base_name.len() > 8
            && m.base_name[..4].eq_ignore_ascii_case("vise")
            && m.base_name[m.base_name.len() - 4..].eq_ignore_ascii_case(".dll")
        {
            let sym = unsafe { get_proc(m.base as H, b"vise_core_bootstrap\0".as_ptr()) };
            if sym != 0 {
                return Some(m.base);
            }
        }
    }
    None
}

/// Whether VISE's own bootstrap-disable env vars (`VISE_XINPUT_NO_BOOTSTRAP` /
/// `VISE_DISABLE_BOOTSTRAP`) are set in this process.
fn external_proxy_bootstrap_disabled_by_env() -> bool {
    vl::vise_env_flag_enabled(crate::env("VISE_XINPUT_NO_BOOTSTRAP").as_deref())
        || vl::vise_env_flag_enabled(crate::env("VISE_DISABLE_BOOTSTRAP").as_deref())
}

/// Detects any external VISE in this process or beside `runtime_exe` on disk.
/// Returns `Some(reason)` when external VISE is detected (or will load imminently).
pub fn detect_external_vise(home: &str, runtime_exe: &str) -> Option<&'static str> {
    let builtin_handle = BUILTIN_MODULE.load(Ordering::Acquire);
    let builtin_core = format!("{home}\\vise\\vise_core.dll");

    // 1. Walk EVERY loaded module in PEB (immune to System32\xinput1_4.dll shadowing).
    for m in enumerate_loaded_modules() {
        if m.base == builtin_handle {
            continue;
        }
        let is_builtin_path =
            !m.full_name.is_empty() && vl::same_win_path(&m.full_name, &builtin_core);
        if is_builtin_path {
            continue;
        }
        if m.base_name.eq_ignore_ascii_case("vise_core.dll") {
            return Some("external vise_core.dll already loaded");
        }
        if m.base_name.eq_ignore_ascii_case("xinput1_4.dll") {
            let has_suppress =
                unsafe { get_proc(m.base as H, b"vise_xinput_get_suppress_mask\0".as_ptr()) }
                    != 0;
            let has_marker =
                unsafe { get_proc(m.base as H, b"vise_xinput_proxy_marker\0".as_ptr()) } != 0;
            if has_suppress || has_marker {
                return Some("external VISE xinput1_4.dll proxy loaded");
            }
        }
        if vl::is_known_external_vise_adapter(&m.base_name) {
            return Some("external VISE adapter loaded");
        }
        if m.base_name.len() > 8
            && m.base_name[..4].eq_ignore_ascii_case("vise")
            && m.base_name[m.base_name.len() - 4..].eq_ignore_ascii_case(".dll")
            && unsafe { get_proc(m.base as H, b"vise_core_bootstrap\0".as_ptr()) } != 0
        {
            return Some("external VISE core module loaded");
        }
    }

    // 2. On-disk runtime-directory pre-flight check (eliminates late-load / async bootstrap races
    //    when a runtime dynamically loads `<runtime_dir>\xinput1_4.dll` after `viper_asi.dll` runs).
    if !runtime_exe.is_empty() && !external_proxy_bootstrap_disabled_by_env() {
        let rt_dir = vl::win_parent_dir(runtime_exe);
        let builtin_dir = format!("{home}\\vise");
        if !rt_dir.is_empty() && !vl::same_win_path(rt_dir, &builtin_dir) {
            let rt_core = format!("{rt_dir}\\vise_core.dll");
            let rt_proxy = format!("{rt_dir}\\xinput1_4.dll");
            if is_regular_file(&rt_core) && is_regular_file(&rt_proxy) {
                if let Some(bytes) = crate::read_file(&rt_proxy, 4 * 1024 * 1024) {
                    if vl::is_vise_proxy_bytes(&bytes) {
                        return Some("external VISE proxy + vise_core.dll present beside runtime");
                    }
                }
            }
        }
    }

    None
}

/// Post-boot safety check called periodically from `lib.rs` and on `apply_changes`.
/// If an external `vise_core.dll` somehow loaded *after* our built-in VISE booted (e.g. via an
/// unknown late-loaded adapter), shuts down our built-in VISE cleanly so two cores never fight.
pub fn check_late_external_and_yield(home: &str) -> bool {
    let builtin = BUILTIN_MODULE.load(Ordering::Acquire);
    if builtin == 0 {
        return false;
    }
    if find_external_core_handle(home).is_none() {
        return false;
    }
    if BUILTIN_MODULE
        .compare_exchange(builtin, 0, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return true;
    }
    VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
    crate::log(
        "vise: external vise_core.dll appeared after built-in VISE boot; shutting down built-in VISE to prevent double-loading",
    );
    let sym = unsafe { get_proc(builtin as H, b"vise_core_shutdown\0".as_ptr()) };
    if sym != 0 {
        // SAFETY: `vise_core_shutdown` is VISE's documented C ABI teardown (`void (*)(void)`).
        let shutdown_fn: ViseCoreShutdownFn = unsafe { core::mem::transmute(sym) };
        unsafe { shutdown_fn() };
    }
    true
}

// ---- Fingerprint of `<home>\vise\` so unrelated VIper Apply Changes never reload VISE ----------

fn fnv1a_mix(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

fn file_stamp(path: &str) -> (u64, u64) {
    let p = wide(path);
    let mut d: crate::FindData = unsafe { core::mem::zeroed() };
    let h = unsafe { crate::FindFirstFileW(p.as_ptr(), &mut d) };
    if h as isize == -1 {
        return (0, 0);
    }
    unsafe { crate::FindClose(h) };
    let size = ((d.size_high as u64) << 32) | (d.size_low as u64);
    let mtime = ((d.times[5] as u64) << 32) | (d.times[4] as u64);
    (size, mtime)
}

fn mix_dir_stamps(mut h: u64, dir: &str, ext: &str) -> u64 {
    let mut entries: Vec<String> = crate::list(dir)
        .into_iter()
        .filter(|(n, is_dir)| {
            !is_dir
                && n.len() > ext.len()
                && n[n.len() - ext.len()..].eq_ignore_ascii_case(ext)
        })
        .map(|(n, _)| n)
        .collect();
    entries.sort_by_key(|n| n.to_ascii_lowercase());
    h = fnv1a_mix(h, &(entries.len() as u64).to_le_bytes());
    for name in entries {
        h = fnv1a_mix(h, name.to_ascii_lowercase().as_bytes());
        h = fnv1a_mix(h, &[0]);
        let (sz, mt) = file_stamp(&format!("{dir}\\{name}"));
        h = fnv1a_mix(h, &sz.to_le_bytes());
        h = fnv1a_mix(h, &mt.to_le_bytes());
    }
    h
}

/// Computes a fast stamp over `<home>\vise\` metadata and active `.asi`/`.luau` files.
fn vise_state_fingerprint(home: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let boot = boot_marker_present(home) as u8;
    h = fnv1a_mix(h, &[boot]);
    for rel in [".viper-vise-store.toml", "vise-settings.toml"] {
        let (sz, mt) = file_stamp(&format!("{home}\\vise\\{rel}"));
        h = fnv1a_mix(h, &sz.to_le_bytes());
        h = fnv1a_mix(h, &mt.to_le_bytes());
    }
    h = mix_dir_stamps(h, &format!("{home}\\vise\\plugins"), ".asi");
    h = mix_dir_stamps(h, &format!("{home}\\vise\\scripts"), ".luau");
    h
}

/// Early probe called when the game image is verified (before imports bind).
/// Returns `(initial_vise_state, defer_builtin_boot)`:
/// - `("external", false)` if external VISE is already loaded,
/// - `("disabled", false)` if `<home>\vise\.viper-boot` is not present,
/// - `("pending", true)` to defer booting built-in `vise_core.dll` until after imports bind +
///   [`SETTLE_AFTER_BOUND_MS`] so an external VISE loaded after `viper_asi.dll` always wins cleanly.
pub fn probe_on_start(home: &str, runtime_exe: &str) -> (&'static str, bool) {
    set_runtime_exe(runtime_exe);
    LAST_VISE_FINGERPRINT.store(vise_state_fingerprint(home), Ordering::Release);
    if let Some(reason) = detect_external_vise(home, runtime_exe) {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        crate::log(&format!(
            "vise: external VISE detected ({reason}) - built-in VISE disabled"
        ));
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
    let sym = unsafe { get_proc(h as H, b"vise_core_bootstrap\0".as_ptr()) };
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
pub fn maybe_boot_on_start(home: &str, runtime_exe: &str) -> &'static str {
    set_runtime_exe(runtime_exe);
    LAST_VISE_FINGERPRINT.store(vise_state_fingerprint(home), Ordering::Release);

    if let Some(reason) = detect_external_vise(home, runtime_exe) {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        crate::log(&format!(
            "vise: external VISE detected ({reason}) - built-in VISE disabled"
        ));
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
/// "Apply Changes" in the in-game VIper overlay — ONLY when `<home>\vise\` actually changed.
#[allow(dead_code)]
pub fn apply_changes(home: &str) -> ApplyOutcome {
    let _ = check_late_external_and_yield(home);

    let fp = vise_state_fingerprint(home);
    let prev = LAST_VISE_FINGERPRINT.swap(fp, Ordering::AcqRel);
    if prev != 0 && fp == prev {
        // Zero VISE files or settings changed (e.g., player only edited a VIper .dll config):
        // do NOT force VISE to reload all plugins.
        return ApplyOutcome::NoOp;
    }

    let runtime_exe = get_runtime_exe();
    if detect_external_vise(home, &runtime_exe).is_some() {
        VISE_STATE.store(STATE_EXTERNAL, Ordering::Release);
        if let Some(h) = find_external_core_handle(home) {
            if trigger_reload(h) {
                crate::log("vise: queued plugin reload on external VISE");
                return ApplyOutcome::ReloadedExternal;
            }
        }
        return ApplyOutcome::NoOp;
    }
    let builtin = BUILTIN_MODULE.load(Ordering::Acquire);
    if builtin != 0 {
        if boot_marker_present(home) && trigger_reload(builtin) {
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
    let sym = unsafe { get_proc(module as H, b"vise_core_reload_plugin\0".as_ptr()) };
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
