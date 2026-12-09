//! Pure-Rust 24-bit BMP encoder, path utilities, and zero-import PEB-resolved
//! Win32 screen capture (`user32.dll` + `gdi32.dll`) for Better Snapmatic.
//!
//! VIper mods are freestanding `#![no_std]` DLLs with zero static Windows imports.
//! All Win32 procedures are resolved dynamically at runtime via `viper::host`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

/// Maximum pixel width for captured Snapmatic photos (keeps BMPs crisp & fast).
pub const PHOTO_MAX_WIDTH: u32 = 1280;
/// Maximum pixel width for captured Reel frames (keeps 400ms frame capture smooth).
pub const REEL_MAX_WIDTH: u32 = 640;

/// Encodes a top-down 32-bit BGRA pixel buffer into a standard uncompressed 24-bit
/// bottom-up Windows `.bmp` byte stream (`BITMAPFILEHEADER` + `BITMAPINFOHEADER` + BGR rows
/// padded to 4-byte boundaries).
pub fn encode_bmp_24(width: u32, height: u32, bgra_top_down: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let expected_in = w.checked_mul(h)?.checked_mul(4)?;
    if bgra_top_down.len() < expected_in {
        return None;
    }

    let raw_row = w.checked_mul(3)?;
    let row_stride = (raw_row + 3) & !3;
    let pad = row_stride - raw_row;
    let pixel_bytes = row_stride.checked_mul(h)?;
    let file_size = 54usize.checked_add(pixel_bytes)?;
    if file_size > u32::MAX as usize {
        return None;
    }

    let mut out = Vec::with_capacity(file_size);

    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved
    out.extend_from_slice(&54u32.to_le_bytes()); // bfOffBits

    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&2835i32.to_le_bytes()); // biXPelsPerMeter (~72 DPI)
    out.extend_from_slice(&2835i32.to_le_bytes()); // biYPelsPerMeter (~72 DPI)
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    out.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    // Bottom-up 24-bit BGR pixel rows with 4-byte alignment padding
    for y in (0..h).rev() {
        let src_row = y * w * 4;
        for x in 0..w {
            let p = src_row + x * 4;
            out.push(bgra_top_down[p]); // B
            out.push(bgra_top_down[p + 1]); // G
            out.push(bgra_top_down[p + 2]); // R
        }
        for _ in 0..pad {
            out.push(0);
        }
    }

    Some(out)
}

/// Downscales a top-down 32-bit BGRA image to at most `max_width` pixels wide
/// (preserving aspect ratio) using fast integer nearest-neighbor sampling.
pub fn downscale_bgra(
    width: u32,
    height: u32,
    bgra: &[u8],
    max_width: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if bgra.len() < expected {
        return None;
    }
    if max_width == 0 || width <= max_width {
        return Some((width, height, bgra[..expected].to_vec()));
    }

    let new_w = max_width;
    let new_h = ((height as u64 * new_w as u64) / width as u64).max(1) as u32;
    let out_len = (new_w as usize).checked_mul(new_h as usize)?.checked_mul(4)?;
    let mut out = vec![0u8; out_len];

    for dy in 0..new_h {
        let sy = ((dy as u64 * height as u64) / new_h as u64) as usize;
        let src_row = sy * (width as usize) * 4;
        let dst_row = (dy as usize) * (new_w as usize) * 4;
        for dx in 0..new_w {
            let sx = ((dx as u64 * width as u64) / new_w as u64) as usize;
            let sp = src_row + sx * 4;
            let dp = dst_row + (dx as usize) * 4;
            out[dp..dp + 4].copy_from_slice(&bgra[sp..sp + 4]);
        }
    }
    Some((new_w, new_h, out))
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

// ---------------------------------------------------------------------------
// Windows x64 PEB-resolved capture + filesystem backend
// ---------------------------------------------------------------------------

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use core::cell::UnsafeCell;
    use core::ffi::c_void;
    use core::mem::MaybeUninit;
    use core::sync::atomic::{AtomicU8, Ordering};
    use viper_rt::sys;

    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
    const SRCCOPY: u32 = 0x00CC_0020;
    const DIB_RGB_COLORS: u32 = 0;

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    type Handle = *mut c_void;

    type FnLoadLibraryW = unsafe extern "system" fn(*const u16) -> *const u8;
    type FnCreateDirectoryW = unsafe extern "system" fn(*const u16, Handle) -> i32;
    type FnGetFileAttributesW = unsafe extern "system" fn(*const u16) -> u32;
    type FnGetCurrentDirectoryW = unsafe extern "system" fn(u32, *mut u16) -> u32;
    type FnGetEnvironmentVariableW = unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32;
    type FnGetModuleFileNameW = unsafe extern "system" fn(Handle, *mut u16, u32) -> u32;

    // user32.dll
    type FnGetForegroundWindow = unsafe extern "system" fn() -> Handle;
    type FnGetClientRect = unsafe extern "system" fn(Handle, *mut Rect) -> i32;
    type FnGetDC = unsafe extern "system" fn(Handle) -> Handle;
    type FnReleaseDC = unsafe extern "system" fn(Handle, Handle) -> i32;

    // gdi32.dll
    type FnCreateCompatibleDC = unsafe extern "system" fn(Handle) -> Handle;
    type FnDeleteDC = unsafe extern "system" fn(Handle) -> i32;
    type FnCreateCompatibleBitmap = unsafe extern "system" fn(Handle, i32, i32) -> Handle;
    type FnSelectObject = unsafe extern "system" fn(Handle, Handle) -> Handle;
    type FnDeleteObject = unsafe extern "system" fn(Handle) -> i32;
    type FnBitBlt =
        unsafe extern "system" fn(Handle, i32, i32, i32, i32, Handle, i32, i32, u32) -> i32;
    type FnGetDIBits = unsafe extern "system" fn(
        Handle,
        Handle,
        u32,
        u32,
        *mut c_void,
        *mut BitmapInfo,
        u32,
    ) -> i32;

    struct CaptureProcs {
        get_foreground_window: FnGetForegroundWindow,
        get_client_rect: FnGetClientRect,
        get_dc: FnGetDC,
        release_dc: FnReleaseDC,
        create_compatible_dc: FnCreateCompatibleDC,
        delete_dc: FnDeleteDC,
        create_compatible_bitmap: FnCreateCompatibleBitmap,
        select_object: FnSelectObject,
        delete_object: FnDeleteObject,
        bit_blt: FnBitBlt,
        get_di_bits: FnGetDIBits,
    }

    struct BackendApi {
        create_directory_w: Option<FnCreateDirectoryW>,
        get_file_attributes_w: Option<FnGetFileAttributesW>,
        get_current_directory_w: Option<FnGetCurrentDirectoryW>,
        get_environment_variable_w: Option<FnGetEnvironmentVariableW>,
        get_module_file_name_w: Option<FnGetModuleFileNameW>,
        capture: Option<CaptureProcs>,
    }

    struct ApiCell(UnsafeCell<MaybeUninit<BackendApi>>);
    unsafe impl Sync for ApiCell {}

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

    unsafe fn load_or_find_module(dll: &str) -> Option<*const u8> {
        viper::host::find_module(dll).or_else(|| {
            let load_lib_ptr = resolve_kernel("LoadLibraryW")?;
            let load_lib: FnLoadLibraryW = core::mem::transmute(load_lib_ptr);
            let wide = to_wide_nul(dll);
            let base = load_lib(wide.as_ptr());
            (!base.is_null()).then_some(base)
        })
    }

    unsafe fn resolve_capture() -> Option<CaptureProcs> {
        let user32 = load_or_find_module("user32.dll")?;
        let gdi32 = load_or_find_module("gdi32.dll")?;

        Some(CaptureProcs {
            get_foreground_window: core::mem::transmute(viper::host::find_export(
                user32,
                "GetForegroundWindow",
            )?),
            get_client_rect: core::mem::transmute(viper::host::find_export(
                user32,
                "GetClientRect",
            )?),
            get_dc: core::mem::transmute(viper::host::find_export(user32, "GetDC")?),
            release_dc: core::mem::transmute(viper::host::find_export(user32, "ReleaseDC")?),
            create_compatible_dc: core::mem::transmute(viper::host::find_export(
                gdi32,
                "CreateCompatibleDC",
            )?),
            delete_dc: core::mem::transmute(viper::host::find_export(gdi32, "DeleteDC")?),
            create_compatible_bitmap: core::mem::transmute(viper::host::find_export(
                gdi32,
                "CreateCompatibleBitmap",
            )?),
            select_object: core::mem::transmute(viper::host::find_export(
                gdi32,
                "SelectObject",
            )?),
            delete_object: core::mem::transmute(viper::host::find_export(
                gdi32,
                "DeleteObject",
            )?),
            bit_blt: core::mem::transmute(viper::host::find_export(gdi32, "BitBlt")?),
            get_di_bits: core::mem::transmute(viper::host::find_export(gdi32, "GetDIBits")?),
        })
    }

    unsafe fn resolve_all() -> BackendApi {
        BackendApi {
            create_directory_w: resolve_kernel("CreateDirectoryW")
                .map(|p| core::mem::transmute(p)),
            get_file_attributes_w: resolve_kernel("GetFileAttributesW")
                .map(|p| core::mem::transmute(p)),
            get_current_directory_w: resolve_kernel("GetCurrentDirectoryW")
                .map(|p| core::mem::transmute(p)),
            get_environment_variable_w: resolve_kernel("GetEnvironmentVariableW")
                .map(|p| core::mem::transmute(p)),
            get_module_file_name_w: resolve_kernel("GetModuleFileNameW")
                .map(|p| core::mem::transmute(p)),
            capture: resolve_capture(),
        }
    }

    fn api() -> &'static BackendApi {
        loop {
            match API_STATE.load(Ordering::Acquire) {
                2 => return unsafe { (*API_CELL.0.get()).assume_init_ref() },
                0 => {
                    if API_STATE
                        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok()
                    {
                        let resolved = unsafe { resolve_all() };
                        unsafe { (*API_CELL.0.get()).write(resolved) };
                        API_STATE.store(2, Ordering::Release);
                        return unsafe { (*API_CELL.0.get()).assume_init_ref() };
                    }
                }
                _ => core::hint::spin_loop(),
            }
        }
    }

    fn dir_exists(path: &str) -> bool {
        let Some(f) = api().get_file_attributes_w else {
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
        let f = api().get_environment_variable_w?;
        let wide_name = to_wide_nul(name);
        let mut buf = [0u16; 1024];
        let len = unsafe { f(wide_name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn current_dir() -> Option<String> {
        let f = api().get_current_directory_w?;
        let mut buf = [0u16; 1024];
        let len = unsafe { f(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    fn host_exe_dir() -> Option<String> {
        let f = api().get_module_file_name_w?;
        let mut buf = [0u16; 1024];
        let len = unsafe { f(core::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len]);
        let (dir, _) = full.rsplit_once(['\\', '/'])?;
        Some(dir.to_string())
    }

    pub fn resolve_game_dir() -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        let mut push_candidate = |raw: Option<String>| {
            if let Some(s) = raw {
                let cleaned = strip_viper_rt_dir(&s);
                if !cleaned.is_empty()
                    && !candidates.iter().any(|c| c.eq_ignore_ascii_case(&cleaned))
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

    pub fn ensure_dir_all(path: &str) -> bool {
        let norm = normalize_dir(path);
        if norm.is_empty() {
            return false;
        }
        if dir_exists(&norm) {
            return true;
        }
        let Some(create_dir) = api().create_directory_w else {
            return false;
        };

        let mut acc = String::new();
        for (idx, part) in norm.split('\\').enumerate() {
            if part.is_empty() {
                continue;
            }
            if idx == 0 && part.ends_with(':') {
                acc.push_str(part);
                acc.push('\\');
                continue;
            }
            if !acc.is_empty() && !acc.ends_with('\\') {
                acc.push('\\');
            }
            acc.push_str(part);
            if !dir_exists(&acc) {
                let wide = to_wide_nul(&acc);
                unsafe {
                    let _ = create_dir(wide.as_ptr(), core::ptr::null_mut());
                }
            }
        }
        dir_exists(&norm)
    }

    pub fn write_bytes(path: &str, data: &[u8]) -> bool {
        let wide = sys::WidePath::join(&[], path);
        sys::write_file_atomic(&wide, data)
    }

    pub fn read_bytes(path: &str, max: usize) -> Option<Vec<u8>> {
        let wide = sys::WidePath::join(&[], path);
        sys::read_file(&wide, max)
    }

    pub fn delete_path(path: &str) -> bool {
        let wide = sys::WidePath::join(&[], path);
        sys::delete_file(&wide)
    }

    /// Captures the foreground game window's client area into a 24-bit `.bmp` byte buffer.
    /// Returns `None` cleanly if GDI/User32 is unavailable, the window is minimized, or capture
    /// is blocked (e.g. exclusive fullscreen).
    pub fn capture_window_bmp(max_width: u32) -> Option<Vec<u8>> {
        let c = api().capture.as_ref()?;
        unsafe {
            let hwnd = (c.get_foreground_window)();
            if hwnd.is_null() {
                return None;
            }
            let mut rect = Rect::default();
            if (c.get_client_rect)(hwnd, &mut rect) == 0 {
                return None;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width <= 0 || height <= 0 || width > 7680 || height > 4320 {
                return None;
            }

            let win_dc = (c.get_dc)(hwnd);
            if win_dc.is_null() {
                return None;
            }

            let mem_dc = (c.create_compatible_dc)(win_dc);
            if mem_dc.is_null() {
                let _ = (c.release_dc)(hwnd, win_dc);
                return None;
            }

            let bmp = (c.create_compatible_bitmap)(win_dc, width, height);
            if bmp.is_null() {
                let _ = (c.delete_dc)(mem_dc);
                let _ = (c.release_dc)(hwnd, win_dc);
                return None;
            }

            let old_obj = (c.select_object)(mem_dc, bmp);
            let blt_ok = (c.bit_blt)(mem_dc, 0, 0, width, height, win_dc, 0, 0, SRCCOPY) != 0;

            let mut pixels: Option<Vec<u8>> = None;
            if blt_ok {
                let byte_len = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|n| n.checked_mul(4));
                if let Some(len) = byte_len {
                    let mut buf = vec![0u8; len];
                    let mut bmi = BitmapInfo {
                        bmi_header: BitmapInfoHeader {
                            bi_size: core::mem::size_of::<BitmapInfoHeader>() as u32,
                            bi_width: width,
                            bi_height: -height, // top-down DIB
                            bi_planes: 1,
                            bi_bit_count: 32,
                            bi_compression: 0,
                            bi_size_image: 0,
                            bi_x_pels_per_meter: 0,
                            bi_y_pels_per_meter: 0,
                            bi_clr_used: 0,
                            bi_clr_important: 0,
                        },
                        bmi_colors: [0],
                    };
                    let scanlines = (c.get_di_bits)(
                        mem_dc,
                        bmp,
                        0,
                        height as u32,
                        buf.as_mut_ptr() as *mut c_void,
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    if scanlines > 0 {
                        pixels = Some(buf);
                    }
                }
            }

            if !old_obj.is_null() {
                let _ = (c.select_object)(mem_dc, old_obj);
            }
            let _ = (c.delete_object)(bmp);
            let _ = (c.delete_dc)(mem_dc);
            let _ = (c.release_dc)(hwnd, win_dc);

            let bgra = pixels?;
            let (out_w, out_h, scaled) =
                downscale_bgra(width as u32, height as u32, &bgra, max_width)?;
            encode_bmp_24(out_w, out_h, &scaled)
        }
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub fn resolve_game_dir() -> Option<String> {
        None
    }

    pub fn ensure_dir_all(_path: &str) -> bool {
        false
    }

    pub fn write_bytes(_path: &str, _data: &[u8]) -> bool {
        false
    }

    pub fn read_bytes(_path: &str, _max: usize) -> Option<Vec<u8>> {
        None
    }

    pub fn delete_path(_path: &str) -> bool {
        false
    }

    pub fn capture_window_bmp(_max_width: u32) -> Option<Vec<u8>> {
        None
    }
}

pub use imp::{
    capture_window_bmp, delete_path, ensure_dir_all, read_bytes, resolve_game_dir, write_bytes,
};
