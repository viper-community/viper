//! Keeps saves that hold custom pieces loadable.
//!
//! A save names a custom piece by its hash, but the mod makes those pieces only once the game
//! runs. Every piece lookup goes through one small function (RVA 0x65FB0: table number in `cl`,
//! hash in `edx`); it is replaced here by the same code that first asks whether the hash is a custom
//! piece not made yet, and then looks up its base instead. The pieces and their bases are kept in
//! `pieces.txt` in the mod's folder, read when the mod is loaded, before any save.

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

use viper_rt::hooks;
use viper_rt::sys;

const WRAPPER: u32 = 0x0006_5FB0;
const WRAPPER_BYTES: [u8; 17] = [0x0f, 0xb6, 0xc1, 0x48, 0x8d, 0x0c, 0x40, 0xc1, 0xe1, 0x04, 0x48, 0x03, 0x0d, 0xff, 0x06, 0xaf, 0x0a];
/// The tables (0x30 bytes each; number 0 is the pieces), and the lookup itself.
const TABLES: u32 = 0x0AB5_66C0;
const LOOKUP: u32 = 0x03E2_4460;
pub const FILE: &str = "pieces.txt";

static TABLES_AT: AtomicUsize = AtomicUsize::new(0);
static LOOKUP_AT: AtomicUsize = AtomicUsize::new(0);
const MOST: usize = 256;
#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicU32 = AtomicU32::new(0);
static HASHES: [AtomicU32; MOST] = [ZERO; MOST];
static BASES: [AtomicU32; MOST] = [ZERO; MOST];
static SAID: AtomicU32 = AtomicU32::new(0);

/// How many custom pieces are known: with none, lookups go straight on.
static COUNT: AtomicU32 = AtomicU32::new(0);
/// Whether each known piece has been made in this game.
static MADE: [AtomicU32; MOST] = [ZERO; MOST];

#[unsafe(naked)]
unsafe extern "system" fn wrapper() {
    core::arch::naked_asm!(
        "movzx eax, cl",
        "lea rcx, [rax + rax*2]",
        "shl ecx, 4",
        "mov rax, qword ptr [rip + {tables}]",
        "add rcx, qword ptr [rax]",
        "mov eax, dword ptr [rip + {count}]",
        "test eax, eax",
        "jz 2f",
        // Everything the game might keep in registers across the lookup is kept.
        "push rcx",
        "push rdx",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "sub rsp, 0x88",
        "movdqu xmmword ptr [rsp + 0x20], xmm0",
        "movdqu xmmword ptr [rsp + 0x30], xmm1",
        "movdqu xmmword ptr [rsp + 0x40], xmm2",
        "movdqu xmmword ptr [rsp + 0x50], xmm3",
        "movdqu xmmword ptr [rsp + 0x60], xmm4",
        "movdqu xmmword ptr [rsp + 0x70], xmm5",
        "call {fix}",
        "movdqu xmm0, xmmword ptr [rsp + 0x20]",
        "movdqu xmm1, xmmword ptr [rsp + 0x30]",
        "movdqu xmm2, xmmword ptr [rsp + 0x40]",
        "movdqu xmm3, xmmword ptr [rsp + 0x50]",
        "movdqu xmm4, xmmword ptr [rsp + 0x60]",
        "movdqu xmm5, xmmword ptr [rsp + 0x70]",
        "add rsp, 0x88",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdx",
        "pop rcx",
        "mov edx, eax",
        "2:",
        "jmp qword ptr [rip + {lookup}]",
        tables = sym TABLES_AT,
        count = sym COUNT,
        fix = sym fix,
        lookup = sym LOOKUP_AT,
    );
}

/// The hash to look up: a custom piece's base while the piece isn't made yet.
extern "system" fn fix(table: usize, hash: u32) -> u32 {
    let n = (COUNT.load(Relaxed) as usize).min(MOST);
    let Some(i) = (0..n).find(|&i| HASHES[i].load(Relaxed) == hash) else { return hash };
    if MADE[i].load(Relaxed) != 0 {
        return hash;
    }
    // SAFETY: the address of the game's table pointer, set when the hook was put in.
    let pieces = unsafe { *(TABLES_AT.load(Relaxed) as *const usize) };
    if table != pieces {
        return hash;
    }
    let base = BASES[i].load(Relaxed);
    if SAID.fetch_add(1, Relaxed) < 5 {
        viper::log!("guard: custom piece {hash:08X} isn't made yet: its base {base:08X} is used");
    }
    base
}

/// The piece has been made: lookups find it from now on.
pub fn made(hash: u32) {
    let n = (COUNT.load(Relaxed) as usize).min(MOST);
    if let Some(i) = (0..n).find(|&i| HASHES[i].load(Relaxed) == hash) {
        MADE[i].store(1, Relaxed);
    }
}

/// Remembers a custom piece and its base.
pub fn know(hash: u32, base: u32) {
    if (0..MOST).any(|i| HASHES[i].load(Relaxed) == hash) {
        return;
    }
    let i = COUNT.load(Relaxed) as usize;
    if i < MOST {
        BASES[i].store(base, Relaxed);
        HASHES[i].store(hash, Relaxed);
        COUNT.store(i as u32 + 1, Relaxed);
    }
}

/// The text of the file: one `hash base` pair a line, in hex.
pub fn text() -> String {
    let mut s = String::new();
    for i in 0..MOST {
        let h = HASHES[i].load(Relaxed);
        if h != 0 {
            s.push_str(&alloc::format!("{h:08X} {:08X}\n", BASES[i].load(Relaxed)));
        }
    }
    s
}

/// Reads the file and puts the hook in. Called when the mod is loaded.
pub fn start() {
    let dir = sys::exe_dir();
    let path = sys::WidePath::join(&[&dir], &alloc::format!("mods\\viper_appearance_menu\\{FILE}"));
    if let Some(bytes) = sys::read_file(&path, 1 << 16) {
        for line in String::from_utf8_lossy(&bytes).lines() {
            let w: Vec<u32> = line.split_whitespace().filter_map(|x| u32::from_str_radix(x, 16).ok()).collect();
            if let [h, b] = w[..] {
                know(h, b);
            }
        }
    }
    let base = hooks::game_base();
    TABLES_AT.store(base + TABLES as usize, Relaxed);
    LOOKUP_AT.store(base + LOOKUP as usize, Relaxed);
    // SAFETY: the bytes are checked before the function is changed; the old code is never run again.
    let r = unsafe { hooks::detour_prologue(base, hooks::game_size(), WRAPPER, &WRAPPER_BYTES, wrapper as *const c_void, None) };
    let n = (0..MOST).filter(|&i| HASHES[i].load(Relaxed) != 0).count();
    match r {
        Ok(_) => viper::log!("guard: piece lookups watched ({n} custom pieces known)"),
        Err(e) => viper::log!("guard: not in place: {e}"),
    }
}
