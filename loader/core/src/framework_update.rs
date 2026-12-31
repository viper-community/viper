//! Zero-EXE background auto-updater inside `viper_core.dll`.
//!
//! - On every game launch (before `load_mods`), [`promote_staged`] atomically renames any
//!   `<dest>.next` files staged by a previous session into place (`mods\*.dll` and
//!   `core\{viper_asi,xinput1_4,version}.dll`). `viper_core.dll.next` itself is promoted earlier
//!   by `viper_asi.dll` / `xinput1_4.dll` / `version.dll` before loading `viper_core.dll`.
//! - After game hooks are live, [`start`] spawns a low-overhead background thread that waits 15 s,
//!   checks the framework manifest (`viper-mods.com` with GitHub Releases fallback) at most once
//!   every 6 hours, downloads any updated framework/default-mod DLLs, verifies exact SHA-256 via
//!   Windows `bcrypt.dll`, and stages them as `<dest>.next` for the next game launch.
//!
//! Dynamically loads `winhttp.dll` and `bcrypt.dll` so `viper_core.dll` keeps zero extra
//! load-time DLL imports, spawns no child processes, and requires no `.exe`.

use super::*;
use core::sync::atomic::AtomicUsize;

const INITIAL_DELAY_MS: u32 = 15_000;
const CHECK_COOLDOWN_SECS: u64 = 6 * 3600;
const MAX_MANIFEST_BYTES: usize = 64 * 1024;
const MAX_DLL_BYTES: usize = 32 * 1024 * 1024;

const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS: u32 = 2;

type FnWinHttpOpen = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> H;
type FnWinHttpSetTimeouts = unsafe extern "system" fn(H, i32, i32, i32, i32) -> i32;
type FnWinHttpSetOption = unsafe extern "system" fn(H, u32, *const c_void, u32) -> i32;
type FnWinHttpConnect = unsafe extern "system" fn(H, *const u16, u16, u32) -> H;
type FnWinHttpOpenRequest =
    unsafe extern "system" fn(H, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> H;
type FnWinHttpSendRequest = unsafe extern "system" fn(H, *const u16, u32, *const u8, u32, u32, usize) -> i32;
type FnWinHttpReceiveResponse = unsafe extern "system" fn(H, H) -> i32;
type FnWinHttpQueryHeaders = unsafe extern "system" fn(H, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32;
type FnWinHttpQueryDataAvailable = unsafe extern "system" fn(H, *mut u32) -> i32;
type FnWinHttpReadData = unsafe extern "system" fn(H, *mut u8, u32, *mut u32) -> i32;
type FnWinHttpCloseHandle = unsafe extern "system" fn(H) -> i32;

type FnBCryptOpenAlgorithmProvider = unsafe extern "system" fn(*mut H, *const u16, *const u16, u32) -> i32;
type FnBCryptCloseAlgorithmProvider = unsafe extern "system" fn(H, u32) -> i32;
type FnBCryptCreateHash = unsafe extern "system" fn(H, *mut H, *mut u8, u32, *const u8, u32, u32) -> i32;
type FnBCryptHashData = unsafe extern "system" fn(H, *const u8, u32, u32) -> i32;
type FnBCryptFinishHash = unsafe extern "system" fn(H, *mut u8, u32, u32) -> i32;
type FnBCryptDestroyHash = unsafe extern "system" fn(H) -> i32;

static WINHTTP_MOD: AtomicUsize = AtomicUsize::new(0);
static BCRYPT_MOD: AtomicUsize = AtomicUsize::new(0);

/// Core files always managed under `<home>\core\`.
const CORE_FILES: &[&str] = &["viper_core.dll", "viper_asi.dll", "xinput1_4.dll", "version.dll"];
/// Default framework mods under `<home>\mods\` (updated only if already installed by the player).
const MANAGED_MODS: &[&str] = &["viper_hotload.dll", "viper_trainer.dll", "viper_kbm.dll"];

/// Promotes any staged `*.dll.next` files in `<home>\core\` and `<home>\mods\` before mods are
/// loaded. Runs synchronously at boot (milliseconds, pure local renames).
pub fn promote_staged(home: &str, mods_dir: &str) {
    let core_dir = format!("{home}\\core");
    for name in &["viper_asi.dll", "xinput1_4.dll", "version.dll"] {
        promote_one(&format!("{core_dir}\\{name}"));
    }
    for name in MANAGED_MODS {
        promote_one(&format!("{mods_dir}\\{name}"));
    }
}

fn promote_one(dest: &str) {
    let staged = format!("{dest}.next");
    if file_size(&staged).is_none() {
        return;
    }
    let (from, to) = (wide(&staged), wide(dest));
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 1) } != 0 {
        log!("framework update: promoted {staged} -> {dest}");
    } else {
        log!(
            "framework update: failed to promote {staged} (error {})",
            last_error()
        );
    }
}

struct StartArgs {
    home: String,
    runtime: String,
}

/// Spawns the one-shot background auto-update + lifecycle ping thread for standalone/zero-exe installs.
pub fn start(home: String, runtime_exe: &str) {
    let runtime = String::from(
        runtime_exe
            .trim()
            .trim_end_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(""),
    );
    let boxed = alloc::boxed::Box::new(StartArgs { home, runtime });
    let raw = alloc::boxed::Box::into_raw(boxed) as H;
    let h = unsafe { CreateThread(core::ptr::null_mut(), 0, worker_entry, raw, 0, core::ptr::null_mut()) };
    if !h.is_null() {
        unsafe { CloseHandle(h) };
    } else {
        unsafe { drop(alloc::boxed::Box::from_raw(raw as *mut StartArgs)) };
    }
}

fn load_or_create_install_id(home: &str) -> String {
    let path = format!("{home}\\install-id.txt");
    if let Some(raw) = read_file(&path, 128) {
        if let Ok(s) = core::str::from_utf8(&raw) {
            let trimmed = s.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= 64
                && trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return String::from(trimmed);
            }
        }
    }
    let mut ft = 0u64;
    unsafe { GetSystemTimeAsFileTime(&mut ft) };
    let seed = vl::mix64(ft ^ now_ms());
    let mut hex = [0u8; 16];
    vl::format_hex_u64(seed, &mut hex);
    let id = format!("ze-{}", core::str::from_utf8(&hex).unwrap_or("0000000000000000"));
    let _ = write_file(&path, format!("{id}\n").as_bytes());
    id
}

fn send_status_ping(stage: &str, runtime: &str, iid: &str) {
    if custom_update_base().is_some() {
        return;
    }
    let rt: String = runtime
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(40)
        .collect();
    let path = format!(
        "/releases/framework/beta/status.txt?v={}&s={stage}&d={rt}&id={iid}",
        vl::VIPER_VERSION
    );
    let _ = http_get("viper-mods.com", &path, 1024);
}

/// Best-effort one-shot failure ping when `viper_core.dll` loads into a runtime but cannot hook
/// the game (e.g. `verify_mapped` mismatch or hook site conflict), so failures never go silent.
pub fn report_failure(home: &str, runtime_exe: &str, reason: &str) {
    if env_set("VIPER_NO_UPDATE") || custom_update_base().is_some() {
        return;
    }
    let state_raw = read_file(&format!("{home}\\.viper-update-state.toml"), 64 * 1024)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (_, offline) = vl::parse_update_channel(&state_raw);
    if offline {
        return;
    }
    let rt = runtime_exe
        .trim()
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("");
    let detail = format!("{reason}_{rt}");
    let iid = load_or_create_install_id(home);
    send_status_ping("game_fail", &detail, &iid);
}

extern "system" fn worker_entry(arg: H) -> u32 {
    let args = unsafe { *alloc::boxed::Box::from_raw(arg as *mut StartArgs) };
    let home = args.home;
    let runtime = args.runtime;
    unsafe { Sleep(INITIAL_DELAY_MS) };

    if env_set("VIPER_NO_UPDATE") {
        return 0;
    }
    let state_raw = read_file(&format!("{home}\\.viper-update-state.toml"), 64 * 1024)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (beta_opt_in, offline) = vl::parse_update_channel(&state_raw);
    if offline {
        return 0;
    }

    let iid = load_or_create_install_id(&home);
    send_status_ping("game_start", &runtime, &iid);

    run_update_check(&home, beta_opt_in);

    // Confirm game stayed alive past initial loading (90 s total after hooks live).
    unsafe { Sleep(75_000) };
    send_status_ping("in_world", &runtime, &iid);
    0
}

fn run_update_check(home: &str, beta_opt_in: bool) {
    let force = env_set("VIPER_FORCE_UPDATE");
    let stamp_path = format!("{home}\\core\\.last-update-check");
    let now = unix_now();
    if !force {
        if let Some(prev) = read_file(&stamp_path, 64)
            .and_then(|b| core::str::from_utf8(&b).ok().and_then(|s| s.trim().parse::<u64>().ok()))
        {
            if now.saturating_sub(prev) < CHECK_COOLDOWN_SECS {
                return;
            }
        }
    }
    let _ = write_file(&stamp_path, format!("{now}\n").as_bytes());

    let is_beta = beta_opt_in || vl::VIPER_VERSION.contains("-beta");
    let manifest_bytes = fetch_manifest(is_beta);
    let Some(manifest_bytes) = manifest_bytes else {
        return;
    };
    let Ok(manifest) = core::str::from_utf8(&manifest_bytes) else {
        return;
    };
    let Some(remote_ver) = vl::json_str_field(manifest, "version") else {
        return;
    };
    let Some(remote_tag) = vl::json_str_field(manifest, "tag") else {
        return;
    };
    if !force && !vl::is_newer_version(vl::VIPER_VERSION, remote_ver) {
        return;
    }

    log!(
        "framework update: {} -> {} ({remote_tag}) available; staging in background",
        vl::VIPER_VERSION,
        remote_ver
    );

    let mut staged_count = 0u32;
    let core_dir = format!("{home}\\core");
    let mods_dir = format!("{home}\\mods");

    for name in CORE_FILES {
        if let Some(want_sha) = vl::manifest_file_sha256(manifest, name) {
            let dest = format!("{core_dir}\\{name}");
            if stage_if_changed(&dest, name, remote_tag, want_sha) {
                staged_count += 1;
            }
        }
    }
    for name in MANAGED_MODS {
        let dest = format!("{mods_dir}\\{name}");
        // Only auto-update default mods the user actually has installed.
        if file_size(&dest).is_none() {
            continue;
        }
        if let Some(want_sha) = vl::manifest_file_sha256(manifest, name) {
            if stage_if_changed(&dest, name, remote_tag, want_sha) {
                staged_count += 1;
            }
        }
    }

    if staged_count > 0 {
        log!(
            "framework update: staged {staged_count} file(s) for {remote_ver}; will apply on next launch"
        );
    }
}

fn stage_if_changed(dest: &str, filename: &str, tag: &str, want_sha: &str) -> bool {
    // Already up to date on disk?
    if let Some(existing) = read_file(dest, MAX_DLL_BYTES) {
        if let Some(have) = sha256_hex(&existing) {
            if have.eq_ignore_ascii_case(want_sha) {
                return false;
            }
        }
    }
    // Already staged with the exact target hash?
    let next_path = format!("{dest}.next");
    if let Some(staged) = read_file(&next_path, MAX_DLL_BYTES) {
        if let Some(have) = sha256_hex(&staged) {
            if have.eq_ignore_ascii_case(want_sha) {
                return false;
            }
        }
    }

    let bytes = if let Some((h, p)) = custom_update_base() {
        http_get_ex(&h.0, h.1, h.2, &format!("{p}/{tag}/{filename}"), MAX_DLL_BYTES)
    } else {
        http_get(
            "viper-mods.com",
            &format!("/releases/framework/{tag}/{filename}"),
            MAX_DLL_BYTES,
        )
        .or_else(|| {
            http_get(
                "github.com",
                &format!("/viper-community/viper/releases/download/{tag}/{filename}"),
                MAX_DLL_BYTES,
            )
        })
    };
    let Some(bytes) = bytes else {
        log!("framework update: failed to download {filename} ({tag})");
        return false;
    };
    let Some(got_sha) = sha256_hex(&bytes) else {
        log!("framework update: SHA-256 unavailable; skipping {filename}");
        return false;
    };
    if !got_sha.eq_ignore_ascii_case(want_sha) {
        log!(
            "framework update: SHA-256 mismatch for {filename} (got {got_sha}, want {want_sha})"
        );
        return false;
    }

    let tmp = format!("{dest}.tmp.{}", unsafe { GetCurrentProcessId() });
    if !write_file(&tmp, &bytes) {
        delete(&tmp);
        log!("framework update: failed to write {tmp}");
        return false;
    }
    let (from, to) = (wide(&tmp), wide(&next_path));
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 1) } == 0 {
        delete(&tmp);
        log!("framework update: failed to stage {next_path} (error {})", last_error());
        return false;
    }
    true
}

fn fetch_manifest(beta: bool) -> Option<Vec<u8>> {
    if let Some((h, p)) = custom_update_base() {
        let chan = if beta { "beta" } else { "latest" };
        return http_get_ex(
            &h.0,
            h.1,
            h.2,
            &format!("{p}/{chan}/framework-manifest.json"),
            MAX_MANIFEST_BYTES,
        );
    }
    if beta {
        if let Some(b) = http_get(
            "viper-mods.com",
            "/releases/framework/beta/framework-manifest.json",
            MAX_MANIFEST_BYTES,
        ) {
            return Some(b);
        }
    }
    http_get(
        "viper-mods.com",
        "/releases/framework/latest/framework-manifest.json",
        MAX_MANIFEST_BYTES,
    )
    .or_else(|| {
        http_get(
            "github.com",
            "/viper-community/viper/releases/latest/download/framework-manifest.json",
            MAX_MANIFEST_BYTES,
        )
    })
}

/// Optional `VIPER_UPDATE_BASE_URL` override for hermetic E2E auto-update tests
/// (e.g. `http://127.0.0.1:18080/fw`). Returns `((host, port, https), base_path)`.
fn custom_update_base() -> Option<((String, u16, bool), String)> {
    let w = wide("VIPER_UPDATE_BASE_URL");
    let mut buf = [0u16; 256];
    let n = unsafe { GetEnvironmentVariableW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    let raw = String::from_utf16_lossy(&buf[..n]);
    let s = raw.trim().trim_end_matches('/');
    let (https, rest) = if let Some(r) = s.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = s.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let (hostport, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (hostport, if https { 443 } else { 80 }),
    };
    Some(((String::from(host), port, https), String::from(path)))
}

fn http_get(host: &str, path: &str, max_bytes: usize) -> Option<Vec<u8>> {
    http_get_ex(host, 443, true, path, max_bytes)
}

fn env_set(name: &str) -> bool {
    let w = wide(name);
    let mut buf = [0u16; 8];
    let n = unsafe { GetEnvironmentVariableW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    n > 0 && buf[0] != b'0' as u16
}

fn load_system_dll(slot: &AtomicUsize, name: &str) -> usize {
    let cached = slot.load(Ordering::Acquire);
    if cached != 0 {
        return cached;
    }
    let dll = wide(name);
    let m = unsafe { LoadLibraryExW(dll.as_ptr(), core::ptr::null_mut(), 0) };
    if m != 0 {
        slot.store(m, Ordering::Release);
    }
    m
}

unsafe fn load_proc(module: usize, name: &[u8]) -> Option<*const c_void> {
    let p = GetProcAddress(module as H, name.as_ptr());
    (!p.is_null()).then_some(p)
}

/// HTTP(S) GET via dynamically loaded `winhttp.dll` (follows 302 redirects, capped at `max_bytes`).
fn http_get_ex(host: &str, port: u16, https: bool, path: &str, max_bytes: usize) -> Option<Vec<u8>> {
    let m = load_system_dll(&WINHTTP_MOD, "winhttp.dll");
    if m == 0 {
        return None;
    }
    unsafe {
        let winhttp_open: FnWinHttpOpen = core::mem::transmute(load_proc(m, b"WinHttpOpen\0")?);
        let winhttp_set_timeouts: FnWinHttpSetTimeouts =
            core::mem::transmute(load_proc(m, b"WinHttpSetTimeouts\0")?);
        let winhttp_set_option: FnWinHttpSetOption =
            core::mem::transmute(load_proc(m, b"WinHttpSetOption\0")?);
        let winhttp_connect: FnWinHttpConnect = core::mem::transmute(load_proc(m, b"WinHttpConnect\0")?);
        let winhttp_open_request: FnWinHttpOpenRequest =
            core::mem::transmute(load_proc(m, b"WinHttpOpenRequest\0")?);
        let winhttp_send_request: FnWinHttpSendRequest =
            core::mem::transmute(load_proc(m, b"WinHttpSendRequest\0")?);
        let winhttp_receive_response: FnWinHttpReceiveResponse =
            core::mem::transmute(load_proc(m, b"WinHttpReceiveResponse\0")?);
        let winhttp_query_headers: FnWinHttpQueryHeaders =
            core::mem::transmute(load_proc(m, b"WinHttpQueryHeaders\0")?);
        let winhttp_query_avail: FnWinHttpQueryDataAvailable =
            core::mem::transmute(load_proc(m, b"WinHttpQueryDataAvailable\0")?);
        let winhttp_read_data: FnWinHttpReadData =
            core::mem::transmute(load_proc(m, b"WinHttpReadData\0")?);
        let winhttp_close: FnWinHttpCloseHandle =
            core::mem::transmute(load_proc(m, b"WinHttpCloseHandle\0")?);

        let ua = wide(&format!("VIperCore/{}", vl::VIPER_VERSION));
        let mut session = winhttp_open(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            core::ptr::null(),
            core::ptr::null(),
            0,
        );
        if session.is_null() {
            session = winhttp_open(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                core::ptr::null(),
                core::ptr::null(),
                0,
            );
        }
        if session.is_null() {
            return None;
        }
        winhttp_set_timeouts(session, 10_000, 10_000, 15_000, 30_000);

        let host_w = wide(host);
        let conn = winhttp_connect(session, host_w.as_ptr(), port, 0);
        if conn.is_null() {
            winhttp_close(session);
            return None;
        }

        let verb_w = wide("GET");
        let path_w = wide(path);
        let req = winhttp_open_request(
            conn,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            core::ptr::null(),
            if https { WINHTTP_FLAG_SECURE } else { 0 },
        );
        if req.is_null() {
            winhttp_close(conn);
            winhttp_close(session);
            return None;
        }

        let policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        winhttp_set_option(
            req,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &policy as *const u32 as *const c_void,
            4,
        );

        let mut result: Option<Vec<u8>> = None;
        if winhttp_send_request(req, core::ptr::null(), 0, core::ptr::null(), 0, 0, 0) != 0
            && winhttp_receive_response(req, core::ptr::null_mut()) != 0
        {
            let mut status: u32 = 0;
            let mut sz: u32 = 4;
            if winhttp_query_headers(
                req,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                core::ptr::null(),
                &mut status as *mut u32 as *mut c_void,
                &mut sz,
                core::ptr::null_mut(),
            ) != 0
                && (200..300).contains(&status)
            {
                let mut out = Vec::new();
                let mut ok = true;
                loop {
                    let mut avail: u32 = 0;
                    if winhttp_query_avail(req, &mut avail) == 0 {
                        ok = false;
                        break;
                    }
                    if avail == 0 {
                        break;
                    }
                    let chunk = (avail as usize).min(65536);
                    if out.len().saturating_add(chunk) > max_bytes {
                        ok = false;
                        break;
                    }
                    let start = out.len();
                    out.resize(start + chunk, 0);
                    let mut read: u32 = 0;
                    if winhttp_read_data(req, out.as_mut_ptr().add(start), chunk as u32, &mut read) == 0 {
                        ok = false;
                        break;
                    }
                    out.truncate(start + read as usize);
                    if read == 0 {
                        break;
                    }
                }
                if ok && !out.is_empty() {
                    result = Some(out);
                }
            }
        }

        winhttp_close(req);
        winhttp_close(conn);
        winhttp_close(session);
        result
    }
}

/// Computes lowercase hex SHA-256 via Windows built-in `bcrypt.dll` (zero extra imports/crates).
fn sha256_hex(data: &[u8]) -> Option<String> {
    let m = load_system_dll(&BCRYPT_MOD, "bcrypt.dll");
    if m == 0 {
        return None;
    }
    unsafe {
        let open_alg: FnBCryptOpenAlgorithmProvider =
            core::mem::transmute(load_proc(m, b"BCryptOpenAlgorithmProvider\0")?);
        let close_alg: FnBCryptCloseAlgorithmProvider =
            core::mem::transmute(load_proc(m, b"BCryptCloseAlgorithmProvider\0")?);
        let create_hash: FnBCryptCreateHash =
            core::mem::transmute(load_proc(m, b"BCryptCreateHash\0")?);
        let hash_data: FnBCryptHashData =
            core::mem::transmute(load_proc(m, b"BCryptHashData\0")?);
        let finish_hash: FnBCryptFinishHash =
            core::mem::transmute(load_proc(m, b"BCryptFinishHash\0")?);
        let destroy_hash: FnBCryptDestroyHash =
            core::mem::transmute(load_proc(m, b"BCryptDestroyHash\0")?);

        let alg_id = wide("SHA256");
        let mut alg: H = core::ptr::null_mut();
        if open_alg(&mut alg, alg_id.as_ptr(), core::ptr::null(), 0) != 0 {
            return None;
        }
        let mut hash: H = core::ptr::null_mut();
        let mut digest = [0u8; 32];
        let ok = create_hash(alg, &mut hash, core::ptr::null_mut(), 0, core::ptr::null(), 0, 0) == 0
            && hash_data(hash, data.as_ptr(), data.len() as u32, 0) == 0
            && finish_hash(hash, digest.as_mut_ptr(), 32, 0) == 0;
        if !hash.is_null() {
            destroy_hash(hash);
        }
        close_alg(alg, 0);
        if !ok {
            return None;
        }
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut s = String::with_capacity(64);
        for &b in &digest {
            s.push(HEX[(b >> 4) as usize] as char);
            s.push(HEX[(b & 0xF) as usize] as char);
        }
        Some(s)
    }
}
