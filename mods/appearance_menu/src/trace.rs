//! Test: which of the game's instructions read a style record while a piece is put on.
//!
//! The page that holds the record is made a guard page. Each access raises an exception that a
//! handler of ours notes (the instruction and the offset in the record), then the instruction
//! runs one step and the page is guarded again. `drain` hands the new notes to the log.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use viper_rt::hooks;
use viper_rt::win32;

const GUARD_HIT: u32 = 0x8000_0001;
const SINGLE_STEP: u32 = 0x8000_0004;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_GUARD: u32 = 0x100;
const CONTINUE: i32 = -1;
const SEARCH: i32 = 0;
/// CONTEXT (x64): where the flags and the instruction pointer are.
const EFLAGS: usize = 0x44;
const RIP: usize = 0xF8;
const RSP: usize = 0x98;
/// Return addresses kept per note: code addresses found on the stack.
const DEPTH: usize = 8;
static REGS: [[AtomicU64; 8]; RING] = [const { [const { AtomicU64::new(0) }; 8] }; RING];
static STACKS: [[AtomicU64; DEPTH]; RING] = [const { [const { AtomicU64::new(0) }; DEPTH] }; RING];
const TRAP: u32 = 0x100;
const RING: usize = 256;

static ARMED: AtomicBool = AtomicBool::new(false);
static EVER: AtomicBool = AtomicBool::new(false);
const MOST: usize = 8;
#[allow(clippy::declare_interior_mutable_const)]
const NONE: AtomicUsize = AtomicUsize::new(0);
static PAGES: [AtomicUsize; MOST] = [NONE; MOST];
static FROMS: [AtomicUsize; MOST] = [NONE; MOST];
static TOS: [AtomicUsize; MOST] = [NONE; MOST];
/// The page whose guard has to be put back after the step.
static STEPPED: AtomicUsize = AtomicUsize::new(0);
static REARM: AtomicBool = AtomicBool::new(false);
static UNTIL: AtomicU64 = AtomicU64::new(0);
static HITS: AtomicU64 = AtomicU64::new(0);
static WRITTEN: AtomicUsize = AtomicUsize::new(0);
#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicU64 = AtomicU64::new(0);
static NOTES: [AtomicU64; RING] = [ZERO; RING];
static PROTECT: AtomicUsize = AtomicUsize::new(0);
/// Instructions (RVAs) whose accesses are not noted.
static IGNORE: [AtomicUsize; 16] = [NONE; 16];

/// Sets the instructions to leave out of the notes.
pub fn ignore(rvas: &[usize]) {
    for (i, slot) in IGNORE.iter().enumerate() {
        slot.store(rvas.get(i).copied().unwrap_or(0), Relaxed);
    }
}

type Protect = unsafe extern "system" fn(*mut c_void, usize, u32, *mut u32) -> i32;
type AddHandler = unsafe extern "system" fn(u32, unsafe extern "system" fn(*mut [usize; 2]) -> i32) -> *mut c_void;

fn guard(page: usize, on: bool) {
    let p = PROTECT.load(Relaxed);
    if p == 0 || page == 0 || (on && !ARMED.load(Relaxed)) {
        return;
    }
    let mut was = 0u32;
    let how = if on { was_protection(page) | PAGE_GUARD } else { was_protection(page) };
    // SAFETY: one page of the game's own data, guarded or not.
    unsafe { core::mem::transmute::<usize, Protect>(p)(page as *mut c_void, 0x1000, how, &mut was) };
}

/// The protection a watched page had before (read-only data stays read-only).
static KEPT: [AtomicUsize; MOST] = [NONE; MOST];
fn was_protection(page: usize) -> u32 {
    (0..MOST).find(|&i| PAGES[i].load(Relaxed) == page).map_or(PAGE_READWRITE, |i| KEPT[i].load(Relaxed) as u32)
}

unsafe extern "system" fn handler(info: *mut [usize; 2]) -> i32 {
    // SAFETY: the system hands a valid record and context.
    unsafe {
        let [record, context] = *info;
        let code = *(record as *const u32);
        if code == GUARD_HIT {
            let at = *((record + 0x28) as *const usize);
            let Some(w) = (0..MOST).find(|&i| PAGES[i].load(Relaxed) == at & !0xFFF && PAGES[i].load(Relaxed) != 0) else {
                return SEARCH;
            };
            let rip = *((context + RIP) as *const usize);
            for i in 0..MOST {
                let (from, to) = (FROMS[i].load(Relaxed), TOS[i].load(Relaxed));
                let rva = rip.wrapping_sub(hooks::game_base());
                if (from..to).contains(&at) && !IGNORE.iter().any(|x| x.load(Relaxed) == rva) {
                    HITS.fetch_add(1, Relaxed);
                    let n = WRITTEN.fetch_add(1, Relaxed) % RING;
                    NOTES[n].store((rip.wrapping_sub(hooks::game_base()) as u64) << 16 | (i as u64) << 12 | (at - from) as u64, Relaxed);
                    // The code addresses on the stack, nearest first: the callers.
                    let rsp = *((context + RSP) as *const usize);
                    let (lo, hi) = (hooks::game_base(), hooks::game_base() + hooks::game_size());
                    let mut k = 0;
                    for q in 0..128 {
                        let v = *((rsp + q * 8) as *const usize);
                        if v > lo + 0x1000 && v < lo + 0x0600_0000 && v < hi && k < DEPTH {
                            STACKS[n][k].store((v - lo) as u64, Relaxed);
                            k += 1;
                        }
                    }
                    for rest in k..DEPTH {
                        STACKS[n][rest].store(0, Relaxed);
                    }
                    // The registers that keep the callers' objects: rbx, rsi, rdi, r12 to r15, rcx.
                    for (r, off) in [0x90usize, 0xA8, 0xB0, 0xD8, 0xE0, 0xE8, 0xF0, 0x80].iter().enumerate() {
                        REGS[n][r].store(*((context + off) as *const u64), Relaxed);
                    }
                }
            }
            // One step, then guard the page again.
            *((context + EFLAGS) as *mut u32) |= TRAP;
            STEPPED.store(PAGES[w].load(Relaxed), Relaxed);
            REARM.store(true, Relaxed);
            return CONTINUE;
        }
        // Any step while ours were ever armed is ours (no debugger here): several threads can
        // step at once, so every watched page is guarded again.
        if code == SINGLE_STEP && EVER.load(Relaxed) {
            REARM.store(false, Relaxed);
            for i in 0..MOST {
                guard(PAGES[i].load(Relaxed), true);
            }
            return CONTINUE;
        }
    }
    SEARCH
}

type Query = unsafe extern "system" fn(*const c_void, *mut [usize; 6], usize) -> usize;

/// Starts watching these ranges (at most 8, each inside one page). Says what happened.
pub fn watch(ranges: &[(usize, usize)]) -> alloc::string::String {
    // SAFETY: plain lookups of the host's functions.
    let (protect, add, query) = unsafe {
        (
            win32::resolve_proc("kernel32.dll", "VirtualProtect"),
            win32::resolve_proc("kernel32.dll", "AddVectoredExceptionHandler"),
            win32::resolve_proc("kernel32.dll", "VirtualQuery"),
        )
    };
    let (Some(protect), Some(add), Some(query)) = (protect, add, query) else { return "no host functions".into() };
    PROTECT.store(protect as usize, Relaxed);
    let mut said = alloc::string::String::new();
    for (i, &(at, len)) in ranges.iter().take(MOST).enumerate() {
        let page = at & !0xFFF;
        let mut info = [0usize; 6];
        // SAFETY: a query of our own process's memory.
        unsafe { core::mem::transmute::<*const c_void, Query>(query)(page as *const c_void, &mut info, 48) };
        // MEMORY_BASIC_INFORMATION: Protect is the u32 at byte 36.
        let prot = (info[4] >> 32) as u32;
        KEPT[i].store(prot as usize, Relaxed);
        PAGES[i].store(page, Relaxed);
        FROMS[i].store(at, Relaxed);
        TOS[i].store(at + len, Relaxed);
        said.push_str(&alloc::format!("{at:X}+{len:X} (protection {prot:X}) "));
    }
    EVER.store(true, Relaxed);
    if !ARMED.swap(true, Relaxed) {
        // SAFETY: the handler lives as long as the process.
        unsafe { core::mem::transmute::<*const c_void, AddHandler>(add)(1, handler) };
    }
    for i in 0..MOST {
        guard(PAGES[i].load(Relaxed), true);
    }
    said
}

/// Stops guarding the pages.
pub fn stop() {
    ARMED.store(false, Relaxed);
    for i in 0..MOST {
        guard(PAGES[i].load(Relaxed), false);
    }
}

/// The reads since `from`: (instruction RVA, offset in the record); where the next starts; all hits.
/// The registers kept with note `i`: rbx, rsi, rdi, r12, r13, r14, r15, rcx.
pub fn regs(i: usize) -> [u64; 8] {
    core::array::from_fn(|k| REGS[i % RING][k].load(Relaxed))
}

/// The callers kept with note `i`.
pub fn stack(i: usize) -> [u64; DEPTH] {
    core::array::from_fn(|k| STACKS[i % RING][k].load(Relaxed))
}

pub fn drain(from: usize) -> (alloc::vec::Vec<(u64, u64)>, usize, u64) {
    // The offset carries the watched range's number in bits 12 and up.
    let _ = &UNTIL;
    let to = WRITTEN.load(Relaxed);
    let start = from.max(to.saturating_sub(RING));
    let out = (start..to)
        .map(|i| {
            let n = NOTES[i % RING].load(Relaxed);
            (n >> 16, (n & 0xFFFF) | (i as u64) << 32)
        })
        .collect();
    (out, to, HITS.load(Relaxed))
}

/// Adds one watched range to the first free place and guards its page.
fn add_watch(at: usize, len: usize) {
    for i in 0..MOST {
        if PAGES[i].load(Relaxed) == 0 {
            KEPT[i].store(PAGE_READWRITE as usize, Relaxed);
            FROMS[i].store(at, Relaxed);
            TOS[i].store(at + len, Relaxed);
            PAGES[i].store(at & !0xFFF, Relaxed);
            guard(at & !0xFFF, true);
            return;
        }
    }
}

/// The function that gets a piece's gathered style info (RVA 0x278F750); the info is its
/// eleventh argument.
const CONSUMER: u32 = 0x0278_F750;
const CONSUMER_PROLOGUE: [u8; 19] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x08, 0x03, 0x00, 0x00];
static CONSUMER_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static WATCHED_KEY: AtomicU64 = AtomicU64::new(0);
static INFOS: AtomicU64 = AtomicU64::new(0);

#[unsafe(naked)]
unsafe extern "system" fn consumer_stub() {
    core::arch::naked_asm!(
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "sub rsp, 0x28",
        "mov rcx, [rsp + 0x48 + 0x50]",
        "call {note}",
        "add rsp, 0x28",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "jmp qword ptr [rip + {orig}]",
        note = sym note_info,
        orig = sym CONSUMER_ORIGINAL,
    );
}

extern "system" fn note_info(info: usize) {
    INFOS.fetch_add(1, Relaxed);
    if info < 0x1_0000 || !ARMED.load(Relaxed) {
        return;
    }
    // SAFETY: the game's own info, just filled.
    let key = unsafe { *((info + 0x10) as *const u64) };
    if key == WATCHED_KEY.load(Relaxed) {
        add_watch(info + 0x10, 8);
    }
}

/// Watches the info of pieces whose model id is `key`, from the moment they are gathered.
pub fn watch_infos(key: u64) -> alloc::string::String {
    WATCHED_KEY.store(key, Relaxed);
    let r = watch(&[]);
    // SAFETY: the prologue is checked by the framework before it is changed.
    let d = unsafe {
        hooks::detour_prologue(hooks::game_base(), hooks::game_size(), CONSUMER, &CONSUMER_PROLOGUE, consumer_stub as *const c_void, Some(&CONSUMER_ORIGINAL))
    };
    alloc::format!("{r} infos: {}", if d.is_ok() && CONSUMER_ORIGINAL.load(Relaxed) != 0 { "hooked" } else { "not hooked" })
}

/// How many infos were seen.
pub fn infos() -> u64 {
    INFOS.load(Relaxed)
}
