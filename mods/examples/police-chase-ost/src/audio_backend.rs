//! PEB-resolved Win32 audio playback (`winmm.dll` MCI) and directory scanning (`kernelbase`/`kernel32`).
//!
//! VIper mods are freestanding `#![no_std]` DLLs with zero static Windows imports. This module
//! resolves `LoadLibraryW`, `FindFirstFileW`/`FindNextFileW`/`FindClose`, `CreateDirectoryW`,
//! `GetFileAttributesW`, `GetCurrentDirectoryW`, `GetEnvironmentVariableW`, `GetModuleFileNameW`,
//! and `winmm.dll!mciSendStringW` dynamically at runtime via `viper::host` (`PEB.Ldr`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const MCI_ALIAS: &str = "viper_chase_ost";

/// A discovered local audio track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Full Windows path (e.g. `C:\Music\ChaseOST\pursuit.mp3`).
    pub path: String,
    /// Display name without folder or extension (e.g. `pursuit`).
    pub title: String,
}

/// Returns true if `name` has an `.mp3` or `.wav` extension (case-insensitive) and contains no `"`
/// (which would break MCI quoted path syntax).
pub fn is_supported_audio_file(name: &str) -> bool {
    if name.contains('"') || name.is_empty() {
        return false;
    }
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    ext.eq_ignore_ascii_case("mp3") || ext.eq_ignore_ascii_case("wav")
}

/// Strips the file extension for a clean HUD/menu title.
pub fn strip_extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => name.to_string(),
    }
}

/// Normalizes slashes to Windows backslashes and trims trailing separators.
pub fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        out.push(if c == '/' { '\\' } else { c });
    }
    while out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

/// Returns true if `path` is an absolute Windows path (drive letter `X:\` or UNC `\\`).
pub fn is_absolute_windows_path(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        || (b.len() >= 2 && b[0] == b'\\' && b[1] == b'\\')
}

/// Joins `dir` and `child` with a single `\`.
pub fn join_path(dir: &str, child: &str) -> String {
    let child = child.trim_start_matches(['\\', '/']);
    if dir.is_empty() {
        return child.to_string();
    }
    if dir.ends_with('\\') {
        format!("{dir}{child}")
    } else {
        format!("{dir}\\{child}")
    }
}

/// Strips any trailing `.viper-rt-*` runtime cache directory component(s) so paths always
/// resolve to the persistent parent game directory instead of the ephemeral runtime folder.
pub fn strip_viper_rt_dir(path: &str) -> String {
    let mut cur = normalize_dir(path);
    loop {
        let Some((parent, leaf)) = cur.rsplit_once('\\') else {
            if starts_with_ignore_ascii_case(&cur, ".viper-rt-") {
                return String::new();
            }
            return cur;
        };
        if starts_with_ignore_ascii_case(leaf, ".viper-rt-") {
            if parent.len() == 2 && parent.as_bytes()[1] == b':' {
                cur = format!("{parent}\\");
            } else {
                cur = parent.to_string();
            }
        } else {
            return cur;
        }
    }
}

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Formats `full` as a clean short path for in-game menus and HUD toasts (e.g.
/// `<game>\mods\viper-police-chase-ost\tracks`).
pub fn short_display_path(full: &str, game_dir: Option<&str>) -> String {
    let norm = normalize_dir(full);
    if let Some(gd) = game_dir {
        let gd_norm = normalize_dir(gd);
        if !gd_norm.is_empty() && starts_with_ignore_ascii_case(&norm, &gd_norm) {
            let rest = &norm[gd_norm.len()..];
            if rest.is_empty() {
                return "<game>".to_string();
            }
            if gd_norm.ends_with('\\') || rest.starts_with('\\') {
                return format!("<game>\\{}", rest.trim_start_matches('\\'));
            }
        }
    }
    if norm.len() <= 48 {
        return norm;
    }
    let parts: Vec<&str> = norm.split('\\').filter(|p| !p.is_empty()).collect();
    if parts.len() >= 3 {
        let prefix = if norm.starts_with("\\\\") {
            format!("\\\\{}", parts[0])
        } else {
            parts[0].to_string()
        };
        let tail1 = parts[parts.len() - 2];
        let tail2 = parts[parts.len() - 1];
        return format!("{prefix}\\...\\{tail1}\\{tail2}");
    }
    norm
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use core::cell::UnsafeCell;
    use core::ffi::c_void;
    use core::mem::MaybeUninit;
    use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
    const INVALID_HANDLE_VALUE: *mut c_void = (-1isize) as *mut c_void;
    const WAIT_OBJECT_0: u32 = 0;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WORKER_TIMEOUT_MS: u32 = 10_000;

    #[repr(C)]
    struct Win32FindDataW {
        dw_file_attributes: u32,
        ft_creation_time: [u32; 2],
        ft_last_access_time: [u32; 2],
        ft_last_write_time: [u32; 2],
        n_file_size_high: u32,
        n_file_size_low: u32,
        dw_reserved0: u32,
        dw_reserved1: u32,
        c_file_name: [u16; 260],
        c_alternate_file_name: [u16; 14],
    }

    type FnLoadLibraryW = unsafe extern "system" fn(*const u16) -> *const u8;
    type FnFindFirstFileW = unsafe extern "system" fn(*const u16, *mut Win32FindDataW) -> *mut c_void;
    type FnFindNextFileW = unsafe extern "system" fn(*mut c_void, *mut Win32FindDataW) -> i32;
    type FnFindClose = unsafe extern "system" fn(*mut c_void) -> i32;
    type FnCreateDirectoryW = unsafe extern "system" fn(*const u16, *mut c_void) -> i32;
    type FnGetFileAttributesW = unsafe extern "system" fn(*const u16) -> u32;
    type FnGetCurrentDirectoryW = unsafe extern "system" fn(u32, *mut u16) -> u32;
    type FnGetEnvironmentVariableW = unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32;
    type FnGetModuleFileNameW = unsafe extern "system" fn(*mut c_void, *mut u16, u32) -> u32;
    type FnCreateThread = unsafe extern "system" fn(
        *mut c_void,
        usize,
        unsafe extern "system" fn(*mut c_void) -> u32,
        *mut c_void,
        u32,
        *mut u32,
    ) -> *mut c_void;
    type FnCreateEventW =
        unsafe extern "system" fn(*mut c_void, i32, i32, *const u16) -> *mut c_void;
    type FnSetEvent = unsafe extern "system" fn(*mut c_void) -> i32;
    type FnWaitForSingleObject = unsafe extern "system" fn(*mut c_void, u32) -> u32;
    type FnCloseHandle = unsafe extern "system" fn(*mut c_void) -> i32;
    type FnMciSendStringW = unsafe extern "system" fn(*const u16, *mut u16, u32, *mut c_void) -> u32;

    struct BackendApi {
        find_first_file_w: FnFindFirstFileW,
        find_next_file_w: FnFindNextFileW,
        find_close: FnFindClose,
        create_directory_w: Option<FnCreateDirectoryW>,
        get_file_attributes_w: Option<FnGetFileAttributesW>,
        get_current_directory_w: Option<FnGetCurrentDirectoryW>,
        get_environment_variable_w: Option<FnGetEnvironmentVariableW>,
        get_module_file_name_w: Option<FnGetModuleFileNameW>,
        create_thread: Option<FnCreateThread>,
        create_event_w: Option<FnCreateEventW>,
        set_event: Option<FnSetEvent>,
        wait_for_single_object: Option<FnWaitForSingleObject>,
        close_handle: Option<FnCloseHandle>,
        mci_send_string_w: Option<FnMciSendStringW>,
    }

    struct ApiCell(UnsafeCell<MaybeUninit<BackendApi>>);
    unsafe impl Sync for ApiCell {}

    // 0 = uninit, 1 = initializing, 2 = ready, 3 = failed
    static API_STATE: AtomicU8 = AtomicU8::new(0);
    static API_CELL: ApiCell = ApiCell(UnsafeCell::new(MaybeUninit::uninit()));

    fn to_wide_nul(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    unsafe fn resolve_kernel(name: &str) -> Option<*const c_void> {
        viper::host::resolve_proc("kernelbase.dll", name)
            .or_else(|| viper::host::resolve_proc("kernel32.dll", name))
    }

    unsafe fn resolve_all() -> Option<BackendApi> {
        let find_first_file_w = resolve_kernel("FindFirstFileW")?;
        let find_next_file_w = resolve_kernel("FindNextFileW")?;
        let find_close = resolve_kernel("FindClose")?;
        let create_directory_w = resolve_kernel("CreateDirectoryW");
        let get_file_attributes_w = resolve_kernel("GetFileAttributesW");
        let get_current_directory_w = resolve_kernel("GetCurrentDirectoryW");
        let get_environment_variable_w = resolve_kernel("GetEnvironmentVariableW");
        let get_module_file_name_w = resolve_kernel("GetModuleFileNameW");
        let create_thread = resolve_kernel("CreateThread");
        let create_event_w = resolve_kernel("CreateEventW");
        let set_event = resolve_kernel("SetEvent");
        let wait_for_single_object = resolve_kernel("WaitForSingleObject");
        let close_handle = resolve_kernel("CloseHandle");

        // Resolve winmm.dll!mciSendStringW (load winmm.dll dynamically if not already mapped).
        let winmm_base = viper::host::find_module("winmm.dll").or_else(|| {
            let load_lib_ptr = resolve_kernel("LoadLibraryW")?;
            let load_lib: FnLoadLibraryW = core::mem::transmute(load_lib_ptr);
            let wide = to_wide_nul("winmm.dll");
            let base = load_lib(wide.as_ptr());
            (!base.is_null()).then_some(base)
        });

        let mci_send_string_w = winmm_base
            .and_then(|base| viper::host::find_export(base, "mciSendStringW"))
            .map(|p| core::mem::transmute::<*const c_void, FnMciSendStringW>(p));

        Some(BackendApi {
            find_first_file_w: core::mem::transmute(find_first_file_w),
            find_next_file_w: core::mem::transmute(find_next_file_w),
            find_close: core::mem::transmute(find_close),
            create_directory_w: create_directory_w.map(|p| core::mem::transmute(p)),
            get_file_attributes_w: get_file_attributes_w.map(|p| core::mem::transmute(p)),
            get_current_directory_w: get_current_directory_w.map(|p| core::mem::transmute(p)),
            get_environment_variable_w: get_environment_variable_w.map(|p| core::mem::transmute(p)),
            get_module_file_name_w: get_module_file_name_w.map(|p| core::mem::transmute(p)),
            create_thread: create_thread.map(|p| core::mem::transmute(p)),
            create_event_w: create_event_w.map(|p| core::mem::transmute(p)),
            set_event: set_event.map(|p| core::mem::transmute(p)),
            wait_for_single_object: wait_for_single_object.map(|p| core::mem::transmute(p)),
            close_handle: close_handle.map(|p| core::mem::transmute(p)),
            mci_send_string_w,
        })
    }

    fn api() -> Option<&'static BackendApi> {
        loop {
            match API_STATE.load(Ordering::Acquire) {
                2 => return Some(unsafe { (*API_CELL.0.get()).assume_init_ref() }),
                3 => return None,
                0 => {
                    if API_STATE
                        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                    {
                        match unsafe { resolve_all() } {
                            Some(resolved) => {
                                unsafe { (*API_CELL.0.get()).write(resolved) };
                                API_STATE.store(2, Ordering::Release);
                                return Some(unsafe { (*API_CELL.0.get()).assume_init_ref() });
                            }
                            None => {
                                API_STATE.store(3, Ordering::Release);
                                return None;
                            }
                        }
                    }
                }
                _ => core::hint::spin_loop(),
            }
        }
    }

    /// Returns true if `winmm.dll!mciSendStringW` is available.
    pub fn is_audio_available() -> bool {
        api().and_then(|a| a.mci_send_string_w).is_some()
    }

    fn dir_exists(path: &str) -> bool {
        let Some(f) = api().and_then(|a| a.get_file_attributes_w) else {
            return false;
        };
        let norm = normalize_dir(path);
        if norm.is_empty() {
            return false;
        }
        let wide = to_wide_nul(&norm);
        let attrs = unsafe { f(wide.as_ptr()) };
        attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0
    }

    fn env_var(name: &str) -> Option<String> {
        let f = api()?.get_environment_variable_w?;
        let wide_name = to_wide_nul(name);
        let mut buf = [0u16; 1024];
        let len = unsafe { f(wide_name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn current_dir() -> Option<String> {
        let f = api()?.get_current_directory_w?;
        let mut buf = [0u16; 1024];
        let len = unsafe { f(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn host_exe_dir() -> Option<String> {
        let f = api()?.get_module_file_name_w?;
        let mut buf = [0u16; 1024];
        let len = unsafe { f(core::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len]);
        let (dir, _) = full.rsplit_once(['\\', '/'])?;
        Some(dir.to_string())
    }

    /// Resolves the persistent game directory (`<game>`), never returning an ephemeral
    /// `.viper-rt-<hash>` runtime cache folder.
    ///
    /// Priority order:
    /// 1. `VIPER_GAME_DIR` environment variable (if set)
    /// 2. `viper::files::game_folder()` (the game's own hooked `GetModuleFileNameW`)
    /// 3. Process current working directory (`GetCurrentDirectoryW`, set to `<game>` by VIper Launcher)
    /// 4. Host process executable directory (`GetModuleFileNameW`, with `.viper-rt-*` stripped)
    ///
    /// Prefers the first candidate that contains an existing `mods\` folder, then the first
    /// existing directory, so cached runtimes outside `<game>` never shadow the real game folder.
    pub fn resolve_game_dir() -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        let mut push_candidate = |raw: Option<String>| {
            if let Some(s) = raw {
                let cleaned = strip_viper_rt_dir(&s);
                if !cleaned.is_empty()
                    && !candidates
                        .iter()
                        .any(|c| c.eq_ignore_ascii_case(&cleaned))
                {
                    candidates.push(cleaned);
                }
            }
        };

        push_candidate(env_var("VIPER_GAME_DIR"));
        let gf = viper::files::game_folder();
        if !gf.is_empty() {
            push_candidate(Some(gf));
        }
        push_candidate(current_dir());
        push_candidate(host_exe_dir());

        for c in &candidates {
            if dir_exists(&join_path(c, "mods")) {
                return Some(c.clone());
            }
        }
        for c in &candidates {
            if dir_exists(c) {
                return Some(c.clone());
            }
        }
        candidates.into_iter().next()
    }

    /// Creates a directory and its parent components (best-effort, ignores already-exists).
    pub fn ensure_dir_all(path: &str) {
        let Some(f) = api().and_then(|a| a.create_directory_w) else {
            return;
        };
        let norm = normalize_dir(path);
        let bytes = norm.as_bytes();
        // Skip drive prefix like `C:\`
        let start = if bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\' {
            3
        } else {
            0
        };
        for (i, ch) in norm.char_indices().skip(start) {
            if ch == '\\' && i > start {
                let sub = &norm[..i];
                let wide = to_wide_nul(sub);
                unsafe { f(wide.as_ptr(), core::ptr::null_mut()) };
            }
        }
        if !norm.is_empty() {
            let wide = to_wide_nul(&norm);
            unsafe { f(wide.as_ptr(), core::ptr::null_mut()) };
        }
    }

    /// Lists all `.mp3` and `.wav` files directly inside `dir` (sorted alphabetically).
    pub fn scan_audio_dir(dir: &str) -> Vec<Track> {
        let mut out = Vec::new();
        let Some(a) = api() else {
            return out;
        };
        let norm = normalize_dir(dir);
        if norm.is_empty() {
            return out;
        }
        let pattern = join_path(&norm, "*");
        let wide_pat = to_wide_nul(&pattern);

        let mut data: Win32FindDataW = unsafe { core::mem::zeroed() };
        let handle = unsafe { (a.find_first_file_w)(wide_pat.as_ptr(), &mut data) };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return out;
        }

        loop {
            let is_dir = (data.dw_file_attributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
            if !is_dir {
                let nul_pos = data
                    .c_file_name
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(data.c_file_name.len());
                let name = String::from_utf16_lossy(&data.c_file_name[..nul_pos]);
                if is_supported_audio_file(&name) {
                    let full_path = join_path(&norm, &name);
                    if !full_path.contains('"') {
                        out.push(Track {
                            path: full_path,
                            title: strip_extension(&name),
                        });
                    }
                }
            }
            let next = unsafe { (a.find_next_file_w)(handle, &mut data) };
            if next == 0 {
                break;
            }
        }
        unsafe { (a.find_close)(handle) };

        out.sort_by(|x, y| x.title.to_ascii_lowercase().cmp(&y.title.to_ascii_lowercase()));
        out
    }

    /// Executes an MCI command string directly on the calling thread via `winmm.dll!mciSendStringW`.
    /// Returns `Ok(response_string)` when MCI returns 0, or `Err(mci_error_code)`.
    ///
    /// IMPORTANT: Windows MCI device aliases are strictly per-thread! All public MCI operations
    /// route through the single dedicated audio worker thread below so `stop`/`close`/`status`
    /// always execute on the exact same OS thread that executed `open`/`play`.
    fn mci_cmd_direct(cmd: &str) -> core::result::Result<String, u32> {
        let Some(f) = api().and_then(|a| a.mci_send_string_w) else {
            return Err(u32::MAX);
        };
        let wide = to_wide_nul(cmd);
        let mut ret_buf = [0u16; 128];
        let code = unsafe {
            f(
                wide.as_ptr(),
                ret_buf.as_mut_ptr(),
                ret_buf.len() as u32,
                core::ptr::null_mut(),
            )
        };
        if code == 0 {
            let nul_pos = ret_buf.iter().position(|&c| c == 0).unwrap_or(ret_buf.len());
            Ok(String::from_utf16_lossy(&ret_buf[..nul_pos]))
        } else {
            Err(code)
        }
    }

    fn mci_stop_and_close_on_worker() {
        let _ = mci_cmd_direct(&format!("stop {MCI_ALIAS} wait"));
        let _ = mci_cmd_direct(&format!("close {MCI_ALIAS} wait"));
        // Because this runs exclusively on our dedicated audio worker thread,
        // `close all wait` only affects MCI devices owned by this thread and
        // guarantees no stale/orphaned track can ever overlap.
        let _ = mci_cmd_direct("close all wait");
    }

    fn mci_set_volume_on_worker(volume_pct: u8) -> core::result::Result<(), u32> {
        let vol_mci = (volume_pct.min(100) as u32) * 10;
        mci_cmd_direct(&format!("setaudio {MCI_ALIAS} volume to {vol_mci}")).map(|_| ())
    }

    fn mci_play_on_worker(path: &str, volume_pct: u8) -> core::result::Result<(), u32> {
        mci_stop_and_close_on_worker();
        // `type mpegvideo` supports both MP3 and WAV plus `setaudio volume` on Windows.
        let open_mpeg = format!("open \"{path}\" type mpegvideo alias {MCI_ALIAS} wait");
        if let Err(first_err) = mci_cmd_direct(&open_mpeg) {
            // Fallback for unusual WAV encodings.
            let open_auto = format!("open \"{path}\" alias {MCI_ALIAS} wait");
            if mci_cmd_direct(&open_auto).is_err() {
                mci_stop_and_close_on_worker();
                return Err(first_err);
            }
        }
        let _ = mci_set_volume_on_worker(volume_pct);
        if let Err(play_err) = mci_cmd_direct(&format!("play {MCI_ALIAS}")) {
            mci_stop_and_close_on_worker();
            return Err(play_err);
        }
        Ok(())
    }

    fn mci_is_playing_on_worker() -> bool {
        match mci_cmd_direct(&format!("status {MCI_ALIAS} mode")) {
            Ok(mode) => mode.trim().eq_ignore_ascii_case("playing"),
            Err(_) => false,
        }
    }

    enum AudioCmd {
        Play { path: String, volume_pct: u8 },
        StopAndClose,
        SetVolume(u8),
        IsPlaying,
        Shutdown,
    }

    enum AudioResp {
        Unit,
        Result(core::result::Result<(), u32>),
        Bool(bool),
    }

    #[derive(Clone, Copy)]
    struct WorkerHandles {
        thread: *mut c_void,
        req_event: *mut c_void,
        done_event: *mut c_void,
    }

    struct SyncCell<T>(UnsafeCell<T>);
    unsafe impl<T> Sync for SyncCell<T> {}

    static CALLER_LOCK: AtomicBool = AtomicBool::new(false);
    // 0 = stopped, 1 = running, 2 = poisoned (timed out)
    static WORKER_STATE: AtomicU8 = AtomicU8::new(0);
    static WORKER_HANDLES: SyncCell<Option<WorkerHandles>> = SyncCell(UnsafeCell::new(None));
    static MAILBOX_REQ: SyncCell<Option<AudioCmd>> = SyncCell(UnsafeCell::new(None));
    static MAILBOX_RESP: SyncCell<Option<AudioResp>> = SyncCell(UnsafeCell::new(None));

    struct CallerGuard;
    impl CallerGuard {
        fn lock() -> Self {
            while CALLER_LOCK
                .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                core::hint::spin_loop();
            }
            Self
        }
    }
    impl Drop for CallerGuard {
        fn drop(&mut self) {
            CALLER_LOCK.store(false, Ordering::Release);
        }
    }

    unsafe extern "system" fn audio_worker_proc(_param: *mut c_void) -> u32 {
        let Some(a) = api() else {
            return 1;
        };
        let (Some(wait), Some(set_event)) = (a.wait_for_single_object, a.set_event) else {
            return 1;
        };
        let Some(handles) = *WORKER_HANDLES.0.get() else {
            return 1;
        };

        loop {
            if wait(handles.req_event, INFINITE) != WAIT_OBJECT_0 {
                break;
            }
            core::sync::atomic::fence(Ordering::Acquire);
            let Some(cmd) = (*MAILBOX_REQ.0.get()).take() else {
                continue;
            };
            match cmd {
                AudioCmd::Play { path, volume_pct } => {
                    let res = mci_play_on_worker(&path, volume_pct);
                    *MAILBOX_RESP.0.get() = Some(AudioResp::Result(res));
                }
                AudioCmd::StopAndClose => {
                    mci_stop_and_close_on_worker();
                    *MAILBOX_RESP.0.get() = Some(AudioResp::Unit);
                }
                AudioCmd::SetVolume(vol) => {
                    let res = mci_set_volume_on_worker(vol);
                    *MAILBOX_RESP.0.get() = Some(AudioResp::Result(res));
                }
                AudioCmd::IsPlaying => {
                    let playing = mci_is_playing_on_worker();
                    *MAILBOX_RESP.0.get() = Some(AudioResp::Bool(playing));
                }
                AudioCmd::Shutdown => {
                    mci_stop_and_close_on_worker();
                    *MAILBOX_RESP.0.get() = Some(AudioResp::Unit);
                    core::sync::atomic::fence(Ordering::Release);
                    let _ = set_event(handles.done_event);
                    break;
                }
            }
            core::sync::atomic::fence(Ordering::Release);
            let _ = set_event(handles.done_event);
        }
        0
    }

    /// Starts the dedicated MCI audio thread if not already running. Must be called under `CallerGuard`.
    fn ensure_worker_locked() -> Option<WorkerHandles> {
        match WORKER_STATE.load(Ordering::Acquire) {
            1 => return unsafe { *WORKER_HANDLES.0.get() },
            2 => return None,
            _ => {}
        }

        let a = api()?;
        let create_thread = a.create_thread?;
        let create_event_w = a.create_event_w?;
        let close_handle = a.close_handle?;

        let req_event =
            unsafe { create_event_w(core::ptr::null_mut(), 0, 0, core::ptr::null()) };
        if req_event.is_null() {
            return None;
        }
        let done_event =
            unsafe { create_event_w(core::ptr::null_mut(), 0, 0, core::ptr::null()) };
        if done_event.is_null() {
            unsafe { close_handle(req_event) };
            return None;
        }

        let initial_handles = WorkerHandles {
            thread: core::ptr::null_mut(),
            req_event,
            done_event,
        };
        unsafe { *WORKER_HANDLES.0.get() = Some(initial_handles) };
        core::sync::atomic::fence(Ordering::Release);

        let thread = unsafe {
            create_thread(
                core::ptr::null_mut(),
                0,
                audio_worker_proc,
                core::ptr::null_mut(),
                0,
                core::ptr::null_mut(),
            )
        };
        if thread.is_null() {
            unsafe {
                *WORKER_HANDLES.0.get() = None;
                close_handle(done_event);
                close_handle(req_event);
            }
            return None;
        }

        let handles = WorkerHandles {
            thread,
            req_event,
            done_event,
        };
        unsafe { *WORKER_HANDLES.0.get() = Some(handles) };
        WORKER_STATE.store(1, Ordering::Release);
        Some(handles)
    }

    fn send_worker_cmd(cmd: AudioCmd, spawn_if_stopped: bool) -> Option<AudioResp> {
        let _guard = CallerGuard::lock();
        if !spawn_if_stopped && WORKER_STATE.load(Ordering::Acquire) != 1 {
            return None;
        }
        let handles = ensure_worker_locked()?;
        let a = api()?;
        let set_event = a.set_event?;
        let wait = a.wait_for_single_object?;

        unsafe {
            *MAILBOX_REQ.0.get() = Some(cmd);
            *MAILBOX_RESP.0.get() = None;
        }
        core::sync::atomic::fence(Ordering::Release);

        if unsafe { set_event(handles.req_event) } == 0 {
            return None;
        }
        let wait_res = unsafe { wait(handles.done_event, WORKER_TIMEOUT_MS) };
        core::sync::atomic::fence(Ordering::Acquire);
        if wait_res == WAIT_OBJECT_0 {
            unsafe { (*MAILBOX_RESP.0.get()).take() }
        } else {
            WORKER_STATE.store(2, Ordering::Release);
            None
        }
    }

    /// Stops and closes any currently open MCI playback handle on the dedicated audio thread.
    pub fn mci_stop_and_close() {
        let _ = send_worker_cmd(AudioCmd::StopAndClose, false);
    }

    /// Opens `path` and starts playing at `volume_pct` (0..=100) on the dedicated audio thread.
    pub fn mci_play(path: &str, volume_pct: u8) -> core::result::Result<(), u32> {
        match send_worker_cmd(
            AudioCmd::Play {
                path: path.to_string(),
                volume_pct,
            },
            true,
        ) {
            Some(AudioResp::Result(res)) => res,
            _ => Err(u32::MAX),
        }
    }

    /// Sets MCI volume (`0..=100` mapped to `0..=1000`) on the dedicated audio thread.
    pub fn mci_set_volume(volume_pct: u8) -> core::result::Result<(), u32> {
        match send_worker_cmd(AudioCmd::SetVolume(volume_pct), false) {
            Some(AudioResp::Result(res)) => res,
            _ => Err(u32::MAX),
        }
    }

    /// Returns true if MCI reports the track is currently playing on the dedicated audio thread.
    pub fn mci_is_playing() -> bool {
        match send_worker_cmd(AudioCmd::IsPlaying, false) {
            Some(AudioResp::Bool(b)) => b,
            _ => false,
        }
    }

    /// Stops any active audio and cleanly shuts down the dedicated audio worker thread (for `on_unload`).
    pub fn mci_shutdown() {
        let _guard = CallerGuard::lock();
        if WORKER_STATE.load(Ordering::Acquire) != 1 {
            return;
        }
        let Some(a) = api() else {
            return;
        };
        let (Some(set_event), Some(wait), Some(close_handle)) =
            (a.set_event, a.wait_for_single_object, a.close_handle)
        else {
            return;
        };
        let Some(handles) = (unsafe { *WORKER_HANDLES.0.get() }) else {
            WORKER_STATE.store(0, Ordering::Release);
            return;
        };

        unsafe {
            *MAILBOX_REQ.0.get() = Some(AudioCmd::Shutdown);
            *MAILBOX_RESP.0.get() = None;
        }
        core::sync::atomic::fence(Ordering::Release);
        let _ = unsafe { set_event(handles.req_event) };
        let _ = unsafe { wait(handles.done_event, 3_000) };
        let _ = unsafe { wait(handles.thread, 3_000) };

        unsafe {
            *WORKER_HANDLES.0.get() = None;
            let _ = close_handle(handles.thread);
            let _ = close_handle(handles.done_event);
            let _ = close_handle(handles.req_event);
        }
        WORKER_STATE.store(0, Ordering::Release);
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub fn is_audio_available() -> bool {
        false
    }
    pub fn resolve_game_dir() -> Option<String> {
        None
    }
    pub fn ensure_dir_all(_path: &str) {}
    pub fn scan_audio_dir(_dir: &str) -> Vec<Track> {
        Vec::new()
    }
    pub fn mci_stop_and_close() {}
    pub fn mci_play(_path: &str, _volume_pct: u8) -> core::result::Result<(), u32> {
        Err(1)
    }
    pub fn mci_set_volume(_volume_pct: u8) -> core::result::Result<(), u32> {
        Err(1)
    }
    pub fn mci_is_playing() -> bool {
        false
    }
    pub fn mci_shutdown() {}
}

pub use imp::{
    ensure_dir_all, is_audio_available, mci_is_playing, mci_play, mci_set_volume, mci_shutdown,
    mci_stop_and_close, resolve_game_dir, scan_audio_dir,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_viper_rt_cache_subfolder() {
        assert_eq!(
            strip_viper_rt_dir(
                r"D:\Games\GTA VI\.viper-rt-5819177841e788c8-ca6f533f782f7b4f"
            ),
            r"D:\Games\GTA VI"
        );
        assert_eq!(
            strip_viper_rt_dir(
                "D:/Games/GTA VI/.viper-rt-5819177841e788c8-ca6f533f782f7b4f/"
            ),
            r"D:\Games\GTA VI"
        );
        assert_eq!(
            strip_viper_rt_dir(r"C:\.viper-rt-aaaa-bbbb"),
            r"C:\"
        );
        assert_eq!(strip_viper_rt_dir(r"D:\Games\GTA VI"), r"D:\Games\GTA VI");
        assert_eq!(strip_viper_rt_dir(".viper-rt-aaaa-bbbb"), "");
    }

    #[test]
    fn short_display_path_uses_game_prefix_when_inside_game_dir() {
        assert_eq!(
            short_display_path(
                r"D:\Games\GTA VI\mods\viper-police-chase-ost\tracks",
                Some(r"D:\Games\GTA VI"),
            ),
            r"<game>\mods\viper-police-chase-ost\tracks"
        );
        assert_eq!(
            short_display_path(r"C:\Music\Chase", Some(r"D:\Games\GTA VI")),
            r"C:\Music\Chase"
        );
        assert_eq!(
            short_display_path(
                r"C:\Media\Library\Documents\VeryLongFolderName\MyMusic\ChaseOST",
                Some(r"D:\Games\GTA VI"),
            ),
            r"C:\...\MyMusic\ChaseOST"
        );
    }

    #[test]
    fn join_path_handles_leading_and_trailing_slashes() {
        assert_eq!(
            join_path(r"D:\Games\GTA VI", "/mods/viper-police-chase-ost/tracks"),
            r"D:\Games\GTA VI\mods/viper-police-chase-ost/tracks"
        );
        assert_eq!(
            join_path(r"D:\Games\GTA VI\", r"\mods\viper-police-chase-ost\tracks"),
            r"D:\Games\GTA VI\mods\viper-police-chase-ost\tracks"
        );
    }
}
