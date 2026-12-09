//! Pure-Rust lossless PNG & 24-bit BMP encoders, environment path expansion,
//! timestamp filename formatting, and zero-import PEB-resolved Win32 full-resolution
//! game window capture (`user32.dll` + `gdi32.dll` + `kernelbase`/`kernel32`) for
//! Screenshot Mod.
//!
//! VIper mods are freestanding `#![no_std]` DLLs with zero static Windows imports.
//! All Win32 procedures are resolved dynamically at runtime via `viper::host`.

use alloc::format;
use alloc::string::{String, ToString};
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
use alloc::vec;
use alloc::vec::Vec;

/// Default destination folder template (Windows environment variable syntax).
pub const DEFAULT_OUTPUT_DIR: &str = "%USERPROFILE%\\Pictures\\GTA_Screenshots";
/// Default filename prefix.
pub const DEFAULT_PREFIX: &str = "GTA6_";

/// Win32 `SYSTEMTIME`-compatible local timestamp layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

// ---------------------------------------------------------------------------
// IEEE 802.3 CRC-32 (for PNG chunks) & Adler-32 (for zlib)
// ---------------------------------------------------------------------------

const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            if (c & 1) != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

/// Computes standard IEEE 802.3 CRC-32 (PNG chunk checksum).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        let idx = ((crc ^ (b as u32)) & 0xFF) as usize;
        crc = CRC32_TABLE[idx] ^ (crc >> 8);
    }
    !crc
}

/// Computes RFC 1950 Adler-32 checksum.
#[cfg(test)]
pub fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for chunk in data.chunks(5552) {
        for &b in chunk {
            s1 += b as u32;
            s2 += s1;
        }
        s1 %= MOD_ADLER;
        s2 %= MOD_ADLER;
    }
    (s2 << 16) | s1
}

// ---------------------------------------------------------------------------
// Lossless PNG encoder (uncompressed / stored DEFLATE blocks in valid zlib)
// ---------------------------------------------------------------------------

/// Encodes a top-down 32-bit BGRA pixel buffer into a 100% spec-compliant,
/// lossless 24-bit RGB `.png` byte stream using stored (uncompressed) DEFLATE
/// blocks inside a valid zlib container (PNG signature + `IHDR` + `IDAT` + `IEND`).
pub fn encode_png_rgb(width: u32, height: u32, bgra_top_down: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let expected_in = w.checked_mul(h)?.checked_mul(4)?;
    if bgra_top_down.len() < expected_in {
        return None;
    }

    // Each PNG scanline = 1 filter byte (0x00 = None) + w * 3 RGB bytes.
    let row_bytes = w.checked_mul(3)?.checked_add(1)?;
    let total_raw = row_bytes.checked_mul(h)?;
    const MAX_STORED_BLOCK: usize = 65535;
    let num_blocks = total_raw.div_ceil(MAX_STORED_BLOCK);
    // Zlib stream: 2-byte header + raw data + 5 bytes per stored block header + 4-byte Adler-32.
    let zlib_len = 2usize
        .checked_add(total_raw)?
        .checked_add(num_blocks.checked_mul(5)?)?
        .checked_add(4)?;
    if zlib_len > u32::MAX as usize {
        return None;
    }

    // Total PNG size = 8 (sig) + 25 (IHDR) + (12 + zlib_len) (IDAT) + 12 (IEND).
    let total_png = 8usize
        .checked_add(25)?
        .checked_add(12)?
        .checked_add(zlib_len)?
        .checked_add(12)?;

    let mut out = Vec::with_capacity(total_png);

    // 1. PNG file signature
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    // 2. IHDR chunk (13 bytes: width, height, bit_depth=8, color_type=2 RGB, comp=0, filter=0, interlace=0)
    out.extend_from_slice(&13u32.to_be_bytes());
    let ihdr_type_start = out.len();
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(8); // bit depth
    out.push(2); // color type: Truecolor RGB
    out.push(0); // compression method: deflate
    out.push(0); // filter method: adaptive
    out.push(0); // interlace method: none
    let ihdr_crc = crc32_ieee(&out[ihdr_type_start..]);
    out.extend_from_slice(&ihdr_crc.to_be_bytes());

    // 3. IDAT chunk (zlib header + stored DEFLATE blocks + Adler-32)
    out.extend_from_slice(&(zlib_len as u32).to_be_bytes());
    let idat_type_start = out.len();
    out.extend_from_slice(b"IDAT");

    // Zlib header: CMF=0x78 (deflate, 32K window), FLG=0x01 ((0x78*256+0x01)%31 == 0)
    out.push(0x78);
    out.push(0x01);

    const MOD_ADLER: u32 = 65521;
    let mut remaining = total_raw;
    let mut block_left = 0usize;
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    let mut adler_count = 0usize;

    #[inline(always)]
    fn push_raw_byte(
        out: &mut Vec<u8>,
        b: u8,
        remaining: &mut usize,
        block_left: &mut usize,
        s1: &mut u32,
        s2: &mut u32,
        adler_count: &mut usize,
    ) {
        if *block_left == 0 {
            let take = (*remaining).min(MAX_STORED_BLOCK);
            let bfinal = if take == *remaining { 1u8 } else { 0u8 };
            let len16 = take as u16;
            let nlen16 = !len16;
            out.push(bfinal);
            out.extend_from_slice(&len16.to_le_bytes());
            out.extend_from_slice(&nlen16.to_le_bytes());
            *block_left = take;
        }
        out.push(b);
        *s1 += b as u32;
        *s2 += *s1;
        *adler_count += 1;
        if *adler_count == 5552 {
            *s1 %= MOD_ADLER;
            *s2 %= MOD_ADLER;
            *adler_count = 0;
        }
        *block_left -= 1;
        *remaining -= 1;
    }

    for y in 0..h {
        // Filter byte: 0 (None)
        push_raw_byte(
            &mut out,
            0x00,
            &mut remaining,
            &mut block_left,
            &mut s1,
            &mut s2,
            &mut adler_count,
        );
        let src_row = y * w * 4;
        for x in 0..w {
            let p = src_row + x * 4;
            let b = bgra_top_down[p];
            let g = bgra_top_down[p + 1];
            let r = bgra_top_down[p + 2];
            push_raw_byte(
                &mut out,
                r,
                &mut remaining,
                &mut block_left,
                &mut s1,
                &mut s2,
                &mut adler_count,
            );
            push_raw_byte(
                &mut out,
                g,
                &mut remaining,
                &mut block_left,
                &mut s1,
                &mut s2,
                &mut adler_count,
            );
            push_raw_byte(
                &mut out,
                b,
                &mut remaining,
                &mut block_left,
                &mut s1,
                &mut s2,
                &mut adler_count,
            );
        }
    }

    s1 %= MOD_ADLER;
    s2 %= MOD_ADLER;
    let adler = (s2 << 16) | s1;
    out.extend_from_slice(&adler.to_be_bytes());

    let idat_crc = crc32_ieee(&out[idat_type_start..]);
    out.extend_from_slice(&idat_crc.to_be_bytes());

    // 4. IEND chunk (0 bytes, fixed CRC-32 = 0xAE426082)
    out.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);

    Some(out)
}

// ---------------------------------------------------------------------------
// 24-bit Windows BMP encoder
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Path, Environment Expansion & Filename Helpers
// ---------------------------------------------------------------------------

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

/// Expands Windows `%VAR%` environment placeholders using `lookup`.
/// Unknown variables are preserved verbatim (matching `ExpandEnvironmentStringsW`).
pub fn expand_env_vars<F>(template: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len() + 32);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b'%') {
                let var_start = i + 1;
                let var_end = var_start + rel_end;
                let var_name = &template[var_start..var_end];
                if !var_name.is_empty() {
                    if let Some(val) = lookup(var_name) {
                        out.push_str(&val);
                        i = var_end + 1;
                        continue;
                    }
                }
                out.push_str(&template[i..=var_end]);
                i = var_end + 1;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    normalize_dir(&out)
}

/// Strips characters that are illegal in Windows filenames from a prefix.
pub fn sanitize_prefix(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.trim().chars() {
        if c.is_control()
            || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        {
            continue;
        }
        out.push(c);
        if out.len() >= 32 {
            break;
        }
    }
    if out.is_empty() {
        DEFAULT_PREFIX.to_string()
    } else {
        out
    }
}

/// Formats a screenshot filename as `<prefix>YYYYMMDD_HHMMSS_NNN.<ext>`.
pub fn format_screenshot_filename(prefix: &str, ts: &SystemTime, seq: u32, ext: &str) -> String {
    let clean_prefix = sanitize_prefix(prefix);
    let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let ext_final = if clean_ext.is_empty() {
        "png"
    } else {
        clean_ext.as_str()
    };
    format!(
        "{}{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}.{}",
        clean_prefix,
        ts.year,
        ts.month.min(99),
        ts.day.min(99),
        ts.hour.min(99),
        ts.minute.min(99),
        ts.second.min(99),
        seq.min(999),
        ext_final
    )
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

    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
    const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const CREATE_ALWAYS: u32 = 2;
    const INVALID_HANDLE_VALUE: isize = -1;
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

    // kernelbase.dll / kernel32.dll
    type FnLoadLibraryW = unsafe extern "system" fn(*const u16) -> *const u8;
    type FnCreateDirectoryW = unsafe extern "system" fn(*const u16, Handle) -> i32;
    type FnGetFileAttributesW = unsafe extern "system" fn(*const u16) -> u32;
    type FnGetEnvironmentVariableW = unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32;
    type FnExpandEnvironmentStringsW = unsafe extern "system" fn(*const u16, *mut u16, u32) -> u32;
    type FnGetLocalTime = unsafe extern "system" fn(*mut SystemTime);
    type FnCreateFileW = unsafe extern "system" fn(
        *const u16,
        u32,
        u32,
        Handle,
        u32,
        u32,
        Handle,
    ) -> Handle;
    type FnWriteFile =
        unsafe extern "system" fn(Handle, *const c_void, u32, *mut u32, Handle) -> i32;
    type FnCloseHandle = unsafe extern "system" fn(Handle) -> i32;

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
        get_environment_variable_w: Option<FnGetEnvironmentVariableW>,
        expand_environment_strings_w: Option<FnExpandEnvironmentStringsW>,
        get_local_time: Option<FnGetLocalTime>,
        create_file_w: Option<FnCreateFileW>,
        write_file: Option<FnWriteFile>,
        close_handle: Option<FnCloseHandle>,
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
            get_environment_variable_w: resolve_kernel("GetEnvironmentVariableW")
                .map(|p| core::mem::transmute(p)),
            expand_environment_strings_w: resolve_kernel("ExpandEnvironmentStringsW")
                .map(|p| core::mem::transmute(p)),
            get_local_time: resolve_kernel("GetLocalTime").map(|p| core::mem::transmute(p)),
            create_file_w: resolve_kernel("CreateFileW").map(|p| core::mem::transmute(p)),
            write_file: resolve_kernel("WriteFile").map(|p| core::mem::transmute(p)),
            close_handle: resolve_kernel("CloseHandle").map(|p| core::mem::transmute(p)),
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

    pub fn path_exists(path: &str) -> bool {
        let Some(f) = api().get_file_attributes_w else {
            return false;
        };
        let norm = normalize_dir(path);
        if norm.is_empty() {
            return false;
        }
        let wide = to_wide_nul(&norm);
        let attrs = unsafe { f(wide.as_ptr()) };
        attrs != INVALID_FILE_ATTRIBUTES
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

    pub fn expand_path(template: &str) -> String {
        let raw = if template.trim().is_empty() {
            DEFAULT_OUTPUT_DIR
        } else {
            template.trim()
        };
        if let Some(f) = api().expand_environment_strings_w {
            let wide_in = to_wide_nul(raw);
            let mut buf = [0u16; 1024];
            let len = unsafe { f(wide_in.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) } as usize;
            if len > 1 && len <= buf.len() {
                // `len` includes the trailing NUL terminator.
                let expanded = String::from_utf16_lossy(&buf[..len - 1]);
                return expand_env_vars(&expanded, env_var);
            }
        }
        expand_env_vars(raw, env_var)
    }

    pub fn get_local_time() -> SystemTime {
        let mut st = SystemTime::default();
        if let Some(f) = api().get_local_time {
            unsafe { f(&mut st) };
        }
        st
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

    pub fn write_file_raw(path: &str, data: &[u8]) -> bool {
        let a = api();
        let (Some(create_file), Some(write_file), Some(close_handle)) =
            (a.create_file_w, a.write_file, a.close_handle)
        else {
            return false;
        };
        let wide = to_wide_nul(path);
        let handle = unsafe {
            create_file(
                wide.as_ptr(),
                GENERIC_WRITE,
                FILE_SHARE_READ,
                core::ptr::null_mut(),
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            )
        };
        if handle.is_null() || handle as isize == INVALID_HANDLE_VALUE {
            return false;
        }

        let mut written_total = 0usize;
        let mut ok = true;
        while written_total < data.len() {
            let chunk_len = (data.len() - written_total).min(16 * 1024 * 1024) as u32;
            let mut written_now = 0u32;
            let res = unsafe {
                write_file(
                    handle,
                    data[written_total..].as_ptr() as *const c_void,
                    chunk_len,
                    &mut written_now,
                    core::ptr::null_mut(),
                )
            };
            if res == 0 || written_now == 0 {
                ok = false;
                break;
            }
            written_total += written_now as usize;
        }

        unsafe {
            let _ = close_handle(handle);
        }
        ok && written_total == data.len()
    }

    /// Captures the foreground game window's client area at full native resolution
    /// as a top-down 32-bit BGRA pixel buffer.
    pub fn capture_window_bgra() -> Option<(u32, u32, Vec<u8>)> {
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

            pixels.map(|buf| (width as u32, height as u32, buf))
        }
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub fn path_exists(_path: &str) -> bool {
        false
    }

    pub fn expand_path(template: &str) -> String {
        normalize_dir(template)
    }

    pub fn get_local_time() -> SystemTime {
        SystemTime::default()
    }

    pub fn ensure_dir_all(_path: &str) -> bool {
        false
    }

    pub fn write_file_raw(_path: &str, _data: &[u8]) -> bool {
        false
    }

    pub fn capture_window_bgra() -> Option<(u32, u32, Vec<u8>)> {
        None
    }
}

pub use imp::{
    capture_window_bgra, ensure_dir_all, expand_path, get_local_time, path_exists, write_file_raw,
};
