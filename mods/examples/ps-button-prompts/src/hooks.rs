//! Chaining Scaleform icon-movie and button-glyph hooks for GTA VI (Scarlett 1.0.2.1).
//!
//! Hooks the same four direct `call rel32` (`0xE8`) sites used by `viper-kbm`:
//! - `0x01A3_00B0` (`URLBuilder::BuildURL` lookup): serves `ps_icons.gfx` for `input_icons.gfx`
//!   and chains `input_icons_ps_next.gfx` to the previous target (`viper_kbm` or the game).
//! - `0x02A5_2D22`, `0x02A5_332A` (`InputIconV2` init): swaps Xbox button IDs to PlayStation
//!   IDs (`200..223`) for the duration of the call, restoring the Xbox ID afterward.
//! - `0x02A5_2F7D` (`sprintf(..., "platform_xbsx.input_icons.Main_Button_%d", id)`): formats
//!   PlayStation button IDs when controller prompts are active.
//!
//! Unlike `viper::hooks::redirect_with_tail_jumps` (which skips when a site is already patched),
//! this installer **chains** onto any existing `E8 <rel32>` target (stock game OR `viper_kbm`'s
//! relay). Because VIper links mods in case-insensitive filename order (`viper_kbm.dll` before
//! `viper_ps_button_prompts.dll`), both mods coexist cleanly:
//! - Using a PlayStation controller -> PlayStation icons (`✕ ○ □ △ L1/L2/L3 R1/R2/R3 Touchpad Options`)
//! - Using Keyboard & Mouse (with `viper_kbm`) -> automatically yields to `viper_kbm`'s keycaps!

use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use crate::ps_art::PsStyle;

static ENABLED: AtomicBool = AtomicBool::new(true);
static STYLE: AtomicU8 = AtomicU8::new(PsStyle::Ps5 as u8);
static CHAINED_ON_KBM: AtomicBool = AtomicBool::new(false);

pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Release);
}

pub fn current_style() -> PsStyle {
    PsStyle::from_u8(STYLE.load(Ordering::Acquire))
}

pub fn set_style(style: PsStyle) {
    STYLE.store(style as u8, Ordering::Release);
}

pub fn is_chained_on_kbm() -> bool {
    CHAINED_ON_KBM.load(Ordering::Acquire)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod runtime {
    use super::*;
    use alloc::format;
    use alloc::vec::Vec;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicU32, AtomicUsize};

    use crate::ps_art::map_xbox_to_ps;
    use viper::host::{
        self, Mutex, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ,
        PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
    };

    const BRANCH_LEN: usize = 5;
    const PAGE_LEN: usize = 4096;
    const RELAY_LEN: usize = 16;

    /// `call 0x01A3_0100` inside Scaleform `URLBuilder::BuildURL`.
    const URL_LOOKUP_CALL: u32 = 0x01A3_00B0;
    const URL_LOOKUP_RVA: u32 = 0x01A3_0100;

    /// `call 0x05CD_EBD0` (`InputIconV2.initializePress/Hold/Mash/Rotate`).
    const ICON_INIT_CALL_0: u32 = 0x02A5_2D22;
    const ICON_INIT_CALL_1: u32 = 0x02A5_332A;
    const ICON_INIT_RVA: u32 = 0x05CD_EBD0;

    /// `call 0x00BB_7840` (`sprintf(buf, "platform_xbsx.input_icons.Main_Button_%d", id)`).
    const MAIN_BUTTON_FMT_CALL: u32 = 0x02A5_2F7D;
    const MAIN_BUTTON_FMT_RVA: u32 = 0x00BB_7840;

    static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
    static ICONS_READY: AtomicBool = AtomicBool::new(false);
    static PREV_URL_LOOKUP: AtomicUsize = AtomicUsize::new(0);
    static PREV_ICON_INIT_0: AtomicUsize = AtomicUsize::new(0);
    static PREV_ICON_INIT_1: AtomicUsize = AtomicUsize::new(0);
    static PREV_MAIN_BUTTON_FMT: AtomicUsize = AtomicUsize::new(0);
    static TRACE_COUNT: AtomicU32 = AtomicU32::new(0);

    /// NUL-terminated `memory:$<addr>,<len>,0:input_icons.gfx` URL for `PS_ICONS_GFX`.
    static PS_ICONS_URL: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    fn c_str<'a>(p: *const u8, max: usize) -> Option<&'a str> {
        if p.is_null() {
            return None;
        }
        // SAFETY: caller passes a NUL-terminated C string; bounded scan at `max`.
        unsafe {
            let mut n = 0usize;
            while n < max && *p.add(n) != 0 {
                n += 1;
            }
            core::str::from_utf8(core::slice::from_raw_parts(p, n)).ok()
        }
    }

    fn parse_u32_prefix(bytes: &[u8]) -> Option<u32> {
        let mut val: u32 = 0;
        let mut any = false;
        for &b in bytes {
            if b.is_ascii_digit() {
                val = val.checked_mul(10)?.checked_add((b - b'0') as u32)?;
                any = true;
            } else {
                break;
            }
        }
        if any { Some(val) } else { None }
    }

    fn parse_main_button_id(p: *const u8, max: usize) -> Option<u32> {
        let s = c_str(p, max)?;
        let marker = "Main_Button_";
        let pos = s.find(marker)?;
        parse_u32_prefix(&s.as_bytes()[pos + marker.len()..])
    }

    #[inline]
    fn should_remap() -> bool {
        ICONS_READY.load(Ordering::Acquire) && is_enabled()
    }

    /// Detects whether a chained `viper_kbm` hook is currently in Keyboard & Mouse mode
    /// (zero side effects: probes `PREV_MAIN_BUTTON_FMT` with Xbox A = 30 into a stack buffer).
    unsafe fn kbm_is_active() -> bool {
        if !CHAINED_ON_KBM.load(Ordering::Acquire) {
            return false;
        }
        let prev_fmt = PREV_MAIN_BUTTON_FMT.load(Ordering::Acquire);
        if prev_fmt == 0 {
            return false;
        }
        let prev: unsafe extern "C" fn(*mut u8, *const u8, u32) -> i32 =
            core::mem::transmute(prev_fmt);
        let mut buf = [0u8; 32];
        prev(buf.as_mut_ptr(), b"%u\0".as_ptr(), 30);
        parse_u32_prefix(&buf) != Some(30)
    }

    unsafe extern "system" fn hook_url_lookup(mgr: *mut c_void, name: *const u8) -> *const u8 {
        let prev_addr = PREV_URL_LOOKUP.load(Ordering::Acquire);
        let prev: unsafe extern "system" fn(*mut c_void, *const u8) -> *const u8 =
            core::mem::transmute(prev_addr);

        // Our movie's root loads the next movie in the chain (either viper_kbm or the game's
        // stock input_icons.gfx) under this internal alias.
        if c_str(name, 256) == Some("input_icons_ps_next.gfx") {
            return prev(mgr, b"input_icons.gfx\0".as_ptr());
        }

        let res = prev(mgr, name);
        if c_str(name, 256) == Some("input_icons.gfx") {
            let ours = PS_ICONS_URL.lock();
            if !ours.is_empty() {
                return ours.as_ptr();
            }
        }
        res
    }

    unsafe fn hook_icon_init_impl(
        prev_addr: usize,
        icon: *mut u8,
        value: *mut u8,
        reset: u8,
    ) -> f64 {
        let prev: unsafe extern "system" fn(*mut u8, *mut u8, u8) -> f64 =
            core::mem::transmute(prev_addr);
        if icon.is_null() || reset != 0 || !should_remap() {
            return prev(icon, value, reset);
        }
        let id_ptr = icon.cast::<u32>();
        let id = id_ptr.read_unaligned();
        if id >= 100 || kbm_is_active() {
            return prev(icon, value, reset);
        }
        let Some(ps_id) = map_xbox_to_ps(id, current_style()) else {
            return prev(icon, value, reset);
        };
        let new_id = ps_id.button_id();
        if TRACE_COUNT.fetch_add(1, Ordering::Relaxed) < 24 {
            viper::log!("ps-prompts: initIcon {id} -> {new_id}");
        }
        id_ptr.write_unaligned(new_id);
        let r = prev(icon, value, reset);
        id_ptr.write_unaligned(id);
        r
    }

    unsafe extern "system" fn hook_icon_init_0(icon: *mut u8, value: *mut u8, reset: u8) -> f64 {
        hook_icon_init_impl(PREV_ICON_INIT_0.load(Ordering::Acquire), icon, value, reset)
    }

    unsafe extern "system" fn hook_icon_init_1(icon: *mut u8, value: *mut u8, reset: u8) -> f64 {
        hook_icon_init_impl(PREV_ICON_INIT_1.load(Ordering::Acquire), icon, value, reset)
    }

    unsafe extern "system" fn hook_main_button_fmt(
        dst: *mut u8,
        fmt: *const u8,
        icon_id: u32,
    ) -> i32 {
        let prev_addr = PREV_MAIN_BUTTON_FMT.load(Ordering::Acquire);
        let base = IMAGE_BASE.load(Ordering::Acquire);
        let prev: unsafe extern "C" fn(*mut u8, *const u8, u32) -> i32 =
            core::mem::transmute(prev_addr);

        let res = prev(dst, fmt, icon_id);
        if !should_remap() || icon_id >= 100 || dst.is_null() {
            return res;
        }

        let stock_fmt = base + MAIN_BUTTON_FMT_RVA as usize;
        if prev_addr != stock_fmt {
            // If viper_kbm already remapped this icon to a K&M keycap, keep its output.
            if let Some(rendered_id) = parse_main_button_id(dst, 128) {
                if rendered_id != icon_id {
                    return res;
                }
            }
        }

        let Some(ps_id) = map_xbox_to_ps(icon_id, current_style()) else {
            return res;
        };
        let orig_sprintf: unsafe extern "C" fn(*mut u8, *const u8, u32) -> i32 =
            core::mem::transmute(stock_fmt);
        orig_sprintf(dst, fmt, ps_id.button_id())
    }

    fn encode_call(from: usize, to: usize) -> Option<[u8; BRANCH_LEN]> {
        let next = from.checked_add(BRANCH_LEN)?;
        let disp = i32::try_from(to as i128 - next as i128).ok()?;
        let mut bytes = [0xE8u8; BRANCH_LEN];
        bytes[1..].copy_from_slice(&disp.to_le_bytes());
        Some(bytes)
    }

    fn encode_relay(to: *const c_void) -> [u8; RELAY_LEN] {
        let mut bytes = [0xCC; RELAY_LEN];
        // jmp qword ptr [rip + 0]
        bytes[..6].copy_from_slice(&[0xFF, 0x25, 0, 0, 0, 0]);
        bytes[6..14].copy_from_slice(&(to as u64).to_le_bytes());
        bytes
    }

    fn alloc_near(image_base: usize, image_size: usize) -> Result<*mut u8, String> {
        let api = host::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        const STEP: usize = 64 * 1024;
        const MAX_DIST: usize = 0x7000_0000;
        let start_hi = (image_base.saturating_add(image_size) + STEP - 1) & !(STEP - 1);
        for step in 0..(MAX_DIST / STEP) {
            let addr = start_hi.saturating_add(step * STEP);
            // SAFETY: probing unmapped VA space with a hint address.
            let p = unsafe {
                (api.virtual_alloc)(
                    addr as *const c_void,
                    PAGE_LEN,
                    MEM_RESERVE | MEM_COMMIT,
                    PAGE_READWRITE,
                )
            };
            if !p.is_null() {
                return Ok(p.cast());
            }
            if let Some(lo) = image_base.checked_sub((step + 1) * STEP) {
                if lo >= 0x10000 {
                    // SAFETY: probing unmapped VA space below image base.
                    let p = unsafe {
                        (api.virtual_alloc)(
                            lo as *const c_void,
                            PAGE_LEN,
                            MEM_RESERVE | MEM_COMMIT,
                            PAGE_READWRITE,
                        )
                    };
                    if !p.is_null() {
                        return Ok(p.cast());
                    }
                }
            }
        }
        Err(String::from(
            "could not allocate executable relay page within 2 GiB of game image",
        ))
    }

    struct ChainSpec {
        call_rva: u32,
        stock_rva: u32,
        replacement: *const c_void,
        prev_slot: &'static AtomicUsize,
    }

    pub unsafe fn install(image_base: usize, image_size: usize) -> Result<(), String> {
        let api = host::api().ok_or_else(|| String::from("host Win32 APIs unavailable"))?;
        IMAGE_BASE.store(image_base, Ordering::Release);

        let specs = [
            ChainSpec {
                call_rva: URL_LOOKUP_CALL,
                stock_rva: URL_LOOKUP_RVA,
                replacement: hook_url_lookup as *const c_void,
                prev_slot: &PREV_URL_LOOKUP,
            },
            ChainSpec {
                call_rva: ICON_INIT_CALL_0,
                stock_rva: ICON_INIT_RVA,
                replacement: hook_icon_init_0 as *const c_void,
                prev_slot: &PREV_ICON_INIT_0,
            },
            ChainSpec {
                call_rva: ICON_INIT_CALL_1,
                stock_rva: ICON_INIT_RVA,
                replacement: hook_icon_init_1 as *const c_void,
                prev_slot: &PREV_ICON_INIT_1,
            },
            ChainSpec {
                call_rva: MAIN_BUTTON_FMT_CALL,
                stock_rva: MAIN_BUTTON_FMT_RVA,
                replacement: hook_main_button_fmt as *const c_void,
                prev_slot: &PREV_MAIN_BUTTON_FMT,
            },
        ];

        // 1. Validate every site is an `E8 <rel32>` direct call and decode its current target.
        let mut prev_targets = Vec::with_capacity(specs.len());
        let mut any_chained = false;
        for spec in &specs {
            let end = (spec.call_rva as usize)
                .checked_add(BRANCH_LEN)
                .ok_or_else(|| String::from("call site RVA overflow"))?;
            if end > image_size {
                return Err(format!("call site {:#x} outside image", spec.call_rva));
            }
            let from = image_base + spec.call_rva as usize;
            let bytes = core::slice::from_raw_parts(from as *const u8, BRANCH_LEN);
            if bytes[0] != 0xE8 {
                return Err(format!(
                    "call site {:#x}: expected 0xE8 call, found {:02x?}",
                    spec.call_rva, bytes
                ));
            }
            let disp = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
            let current_target = (from + BRANCH_LEN).wrapping_add(disp as isize as usize);
            if current_target != image_base + spec.stock_rva as usize {
                any_chained = true;
            }
            prev_targets.push(current_target);
        }

        // 2. Prepare embedded movie memory URL before patching URL_LOOKUP_CALL.
        let gfx = crate::icon_movie::PS_ICONS_GFX;
        let mut url = format!(
            "memory:${:016X},{},0:input_icons.gfx",
            gfx.as_ptr() as usize,
            gfx.len()
        )
        .into_bytes();
        url.push(0);
        *PS_ICONS_URL.lock() = url;

        // 3. Allocate nearby relay page and build stubs.
        let relay_page = alloc_near(image_base, image_size)?;
        let mut patches = Vec::with_capacity(specs.len());
        for (i, spec) in specs.iter().enumerate() {
            let relay_addr = relay_page as usize + i * RELAY_LEN;
            let from = image_base + spec.call_rva as usize;
            let Some(encoded) = encode_call(from, relay_addr) else {
                (api.virtual_free)(relay_page.cast(), 0, MEM_RELEASE);
                return Err(format!(
                    "relay {relay_addr:#x} out of rel32 range from {from:#x}"
                ));
            };
            let stub = encode_relay(spec.replacement);
            core::ptr::copy_nonoverlapping(stub.as_ptr(), relay_addr as *mut u8, RELAY_LEN);
            patches.push((from, encoded));
        }

        let mut old_relay = 0u32;
        if (api.virtual_protect)(
            relay_page.cast(),
            PAGE_LEN,
            PAGE_EXECUTE_READ,
            &mut old_relay,
        ) == 0
        {
            (api.virtual_free)(relay_page.cast(), 0, MEM_RELEASE);
            return Err(String::from("VirtualProtect(RX) on relay page failed"));
        }
        (api.flush_instruction_cache)((api.get_current_process)(), relay_page.cast(), PAGE_LEN);

        // 4. Publish previous targets BEFORE patching call sites so live calls never see 0.
        CHAINED_ON_KBM.store(any_chained, Ordering::Release);
        for (spec, prev) in specs.iter().zip(prev_targets.into_iter()) {
            spec.prev_slot.store(prev, Ordering::Release);
        }
        ICONS_READY.store(true, Ordering::Release);

        // 5. Patch each call site.
        for (from, encoded) in patches {
            let mut old = 0u32;
            if (api.virtual_protect)(
                from as *const c_void,
                BRANCH_LEN,
                PAGE_EXECUTE_READWRITE,
                &mut old,
            ) == 0
            {
                return Err(format!("VirtualProtect(RWX) at {from:#x} failed"));
            }
            core::ptr::copy_nonoverlapping(encoded.as_ptr(), from as *mut u8, BRANCH_LEN);
            let mut unused = 0u32;
            (api.virtual_protect)(from as *const c_void, BRANCH_LEN, old, &mut unused);
            (api.flush_instruction_cache)(
                (api.get_current_process)(),
                from as *const c_void,
                BRANCH_LEN,
            );
        }

        viper::log!(
            "ps-prompts: installed ({} bytes ps_icons.gfx, chained_on_kbm={})",
            gfx.len(),
            any_chained
        );
        Ok(())
    }
}

/// Installs the PlayStation icon-movie and button-glyph hooks.
///
/// # Safety
/// `image_base..image_base + image_size` must be the mapped Scarlett 1.0.2.1 game image.
pub unsafe fn install(image_base: usize, image_size: usize) -> Result<(), String> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        runtime::install(image_base, image_size)
    }
    #[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
    {
        let _ = (image_base, image_size);
        Ok(())
    }
}
