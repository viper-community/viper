//! Active-module receipts: what `viper_core.dll` actually mapped for every mod.
//!
//! For each mod image it maps, the loader records the SHA-256 of the exact bytes of the file the
//! system loader mapped (the per-process cache copy, read through a handle that denies writers,
//! deleters and renamers from before `LoadLibraryExW` until after), the SHA-256 of the source file
//! in the mods folder it was copied from, both files' identities (volume serial, file index, size,
//! last write), and the image base / size / PE timestamp read from the mapping. It publishes that
//! as a [`bus::ModuleRow`] in the shared bus's append-only module table (bus layout v1 unchanged;
//! `VIPER_LINK` ABI unchanged), retires the row when it unloads or replaces the image, and answers
//! the overlay pipe's `list_mods` with every receipt bound to its live bus slot.

use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::addr_of_mut;

use viper_rt::bus::{self, FileId, ModuleFacts, ModuleRow, ModuleView};

use super::*;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetFileInformationByHandle(h: H, info: *mut [u32; 13]) -> i32;
    fn AcquireSRWLockExclusive(lock: *mut usize);
    fn ReleaseSRWLockExclusive(lock: *mut usize);
}

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_ALL: u32 = 1 | 2 | 4;
const OPEN_EXISTING: u32 = 3;

/// A receipt as `viper_core` keeps it for a live mod: the row it publishes and the full paths.
#[derive(Clone)]
pub struct Receipt {
    pub row: ModuleRow,
    pub source_path: String,
    pub loaded_path: String,
    /// Whether the row is in the bus table (false: no bus, or every row active).
    pub published: bool,
}

/// An open file: its handle (closed on drop), bytes and identity.
struct Opened {
    h: H,
    bytes: Vec<u8>,
    id: Option<FileId>,
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}

fn file_id(h: H) -> Option<FileId> {
    // BY_HANDLE_FILE_INFORMATION: attributes, 3 FILETIMEs (creation, access, write at dwords 5-6),
    // volume serial (7), size high/low (8, 9), links (10), file index high/low (11, 12).
    let mut i = [0u32; 13];
    if unsafe { GetFileInformationByHandle(h, &mut i) } == 0 {
        return None;
    }
    Some(FileId {
        volume_serial: i[7],
        _pad: 0,
        file_index: (i[11] as u64) << 32 | i[12] as u64,
        size: (i[8] as u64) << 32 | i[9] as u64,
        last_write: (i[6] as u64) << 32 | i[5] as u64,
    })
}

/// Opens and reads a whole file (at most `max` bytes). `share` is the `FILE_SHARE_*` mode: with
/// [`FILE_SHARE_READ`] alone, nobody can write, delete or rename it while the result lives.
fn open_read(path: &str, max: usize, share: u32) -> Option<Opened> {
    let p = wide(path);
    let h = unsafe {
        CreateFileW(
            p.as_ptr(),
            GENERIC_READ,
            share,
            core::ptr::null_mut(),
            OPEN_EXISTING,
            0x80,
            core::ptr::null_mut(),
        )
    };
    if h as isize == -1 {
        return None;
    }
    let mut f = Opened {
        h,
        bytes: Vec::new(),
        id: None,
    };
    let mut size = 0i64;
    if unsafe { GetFileSizeEx(h, &mut size) } == 0 || size < 0 || size as usize > max {
        return None;
    }
    f.bytes.resize(size as usize, 0);
    let mut at = 0usize;
    while at < f.bytes.len() {
        let mut n = 0u32;
        let chunk = (f.bytes.len() - at).min(1 << 24) as u32;
        if unsafe { ReadFile(h, f.bytes.as_mut_ptr().add(at), chunk, &mut n, core::ptr::null_mut()) } == 0 || n == 0 {
            return None;
        }
        at += n as usize;
    }
    f.id = file_id(h);
    Some(f)
}

/// Reads a mod's source file with its identity.
pub fn read_source(path: &str, max: usize) -> Option<(Vec<u8>, Option<FileId>)> {
    let mut f = open_read(path, max, FILE_SHARE_ALL)?;
    let bytes = core::mem::take(&mut f.bytes);
    Some((bytes, f.id))
}

fn base_name(path: &str) -> &str {
    path.rsplit_once('\\').map_or(path, |(_, n)| n)
}

/// Maps the cache copy `copy` of the mod `source_path` (whose bytes are `source`) with the system
/// loader and returns its base and receipt (loader slot and generation still unset: see
/// [`publish`]). `Err` is the loader's `GetLastError`.
pub fn load_copy(copy: &str, source_path: &str, source: &[u8], source_id: Option<FileId>) -> Result<(usize, Receipt), u32> {
    // Hold the copy open, denying writers / deleters / renamers, across the mapping: the bytes we
    // hash are then the bytes the system loader maps. If it can't be opened that way (another
    // process has it open for writing), read it shared and say so.
    let mut locked = open_read(copy, rthot::MAX_DLL, FILE_SHARE_READ);
    let w = wide(copy);
    let mut base = unsafe { LoadLibraryExW(w.as_ptr(), core::ptr::null_mut(), 0) };
    if base == 0 && locked.is_some() {
        // Never let the receipt cost a mod: retry without our handle in the way.
        let e = last_error();
        locked = None;
        base = unsafe { LoadLibraryExW(w.as_ptr(), core::ptr::null_mut(), 0) };
        if base != 0 {
            log!(
                "mod {}: mapped only without the receipt's read lock (first try: error {e})",
                base_name(source_path)
            );
        }
    }
    if base == 0 {
        return Err(last_error());
    }
    let was_locked = locked.is_some();
    let loaded = match locked {
        Some(f) => Some(f),
        None => open_read(copy, rthot::MAX_DLL, FILE_SHARE_ALL),
    };
    let (loaded_bytes, loaded_id) = match &loaded {
        Some(f) => (f.bytes.as_slice(), f.id),
        None => (source, None),
    };
    // SAFETY: the image the system loader just mapped; its headers (at least a page) are readable.
    let headers = unsafe { core::slice::from_raw_parts(base as *const u8, 0x400) };
    let mapped = bus::pe_identity(headers).unwrap_or((0, 0));
    let row = ModuleFacts {
        loader: bus::MODULE_LOADER_CORE,
        loader_slot: 0,
        loader_generation: 0,
        image_base: base as u64,
        mapped,
        loaded_bytes,
        source_bytes: source,
        locked_read: was_locked && loaded.is_some(),
        source_id,
        loaded_id,
        source_name: base_name(source_path),
        loaded_name: base_name(copy),
        now_ms: hot::qpc_now_ms(),
    }
    .row();
    drop(loaded);
    Ok((
        base,
        Receipt {
            row,
            source_path: String::from(source_path),
            loaded_path: String::from(copy),
            published: false,
        },
    ))
}

/// The bus, created here when no mod has created it yet (the loader maps mods before any runs).
fn ensure_bus() -> Option<usize> {
    if let Some(b) = hot::find_bus() {
        return Some(b);
    }
    for &addr in &bus::ADDRESSES {
        let p = unsafe { VirtualAlloc(addr, bus::SIZE, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        if p == addr {
            // SAFETY: freshly committed, zeroed, ours.
            unsafe { bus::init_header(addr as *mut bus::Block) };
            log!("bus: created at {addr:#x} for module receipts");
            return hot::find_bus();
        }
        if let Some(b) = hot::find_bus() {
            return Some(b);
        }
    }
    None
}

/// Runs `f` on the bus block under its lock.
fn with_locked<R>(b: usize, f: impl FnOnce(*mut bus::Block) -> R) -> R {
    let block = b as *mut bus::Block;
    // SAFETY: a live bus block; its lock word is an SRWLOCK every mod takes the same way.
    unsafe {
        let lock = addr_of_mut!((*block).header.lock);
        AcquireSRWLockExclusive(lock);
        let r = f(block);
        ReleaseSRWLockExclusive(lock);
        r
    }
}

/// Publishes `r` as the active image of loader slot `slot`, generation `generation` (retiring the
/// slot's previous image), and fills its receipt id and binding.
pub fn publish(r: &mut Receipt, slot: usize, generation: u32) {
    r.row.loader_slot = slot as u16;
    r.row.loader_generation = generation;
    let Some(b) = ensure_bus() else {
        log!("receipt {}: no bus; kept local", r.row.source_name());
        return;
    };
    let now = hot::qpc_now_ms();
    let out = with_locked(b, |block| {
        // SAFETY: inside the committed block (checked at compile time), under its lock.
        let t = unsafe { &mut *((block as usize + bus::MODULE_TABLE_OFFSET) as *mut bus::ModuleTable) };
        if !t.ready() {
            return None;
        }
        let id = t.publish(&r.row, now)?;
        t.rows.iter().find(|x| x.receipt_id == id).copied()
    });
    match out {
        Some(row) => {
            r.row = row;
            r.published = true;
            log!(
                "receipt #{} {} gen {}: {:#x}+{:#x} ts {:#010x} sha256 {}{}",
                row.receipt_id,
                row.source_name(),
                generation,
                row.image_base,
                row.image_size,
                row.pe_timestamp,
                viper_rt::sha256::hex(&row.sha256),
                if row.flags & bus::MODULE_FLAG_SOURCE_MATCHES == 0 {
                    " (differs from source!)"
                } else {
                    ""
                }
            );
        }
        None => log!(
            "receipt {}: the bus module table is full or foreign; kept local",
            r.row.source_name()
        ),
    }
}

/// Marks the image at `base` retired (unloaded or replaced).
pub fn retire(base: usize) {
    let Some(b) = hot::find_bus() else { return };
    let now = hot::qpc_now_ms();
    with_locked(b, |block| {
        // SAFETY: as in `publish`.
        let t = unsafe { &mut *((block as usize + bus::MODULE_TABLE_OFFSET) as *mut bus::ModuleTable) };
        if t.magic == bus::MODULE_MAGIC {
            t.retire(base as u64, now);
        }
    });
}

/// Every receipt in the bus table with its live bus-slot binding, oldest first.
pub fn views() -> Vec<ModuleView> {
    let Some(b) = hot::find_bus() else { return Vec::new() };
    let now = hot::qpc_now_ms();
    // SAFETY: a live bus block, under its lock.
    with_locked(b, |block| unsafe { bus::module_views_at(block, now) })
}

fn json_file_id(o: &mut String, id: &FileId) {
    o.push_str(&format!(
        "{{\"volume_serial\":{},\"file_index\":\"{:#x}\",\"size\":{},\"last_write\":{}}}",
        id.volume_serial, id.file_index, id.size, id.last_write
    ));
}

/// The receipt fields of one module as JSON object members (no braces), for `list_mods`.
pub fn json_fields(o: &mut String, row: &ModuleRow, view: Option<&ModuleView>, paths: Option<(&str, &str)>, published: bool) {
    let hex = viper_rt::sha256::hex;
    o.push_str(&format!(
        "\"receipt_id\":{},\"published\":{},\"retired\":{},\"loader\":\"{}\",\"loader_slot\":{},\"loader_generation\":{},\"image_base\":\"{:#x}\",\"image_size\":{},\"pe_timestamp\":{},\"file_size\":{},\"sha256\":\"{}\",\"source_sha256\":\"{}\",\"source_matches\":{},\"locked_read\":{},\"headers_match\":{},\"binding\":\"{}\",\"binding_ok\":{},\"loaded_at_ms\":{},\"retired_at_ms\":{}",
        row.receipt_id,
        published,
        row.state == bus::MODULE_RETIRED,
        if row.loader == bus::MODULE_LOADER_HOT { "hotreload" } else { "core" },
        row.loader_slot,
        row.loader_generation,
        row.image_base,
        row.image_size,
        row.pe_timestamp,
        row.file_size,
        hex(&row.sha256),
        hex(&row.source_sha256),
        row.flags & bus::MODULE_FLAG_SOURCE_MATCHES != 0,
        row.flags & bus::MODULE_FLAG_LOCKED_READ != 0,
        row.flags & bus::MODULE_FLAG_HEADERS_MATCH != 0,
        hex(&row.binding),
        published && row.binding_ok(),
        row.loaded_at_ms,
        row.retired_at_ms,
    ));
    o.push_str(",\"source_file\":");
    json_str(o, row.source_name());
    o.push_str(",\"loaded_file\":");
    json_str(o, row.loaded_name());
    if let Some((src, loaded)) = paths {
        o.push_str(",\"source_path\":");
        json_str(o, src);
        o.push_str(",\"loaded_path\":");
        json_str(o, loaded);
    }
    o.push_str(",\"source_id\":");
    if row.flags & bus::MODULE_FLAG_SOURCE_ID != 0 {
        json_file_id(o, &row.source_id);
    } else {
        o.push_str("null");
    }
    o.push_str(",\"loaded_id\":");
    if row.flags & bus::MODULE_FLAG_LOADED_ID != 0 {
        json_file_id(o, &row.loaded_id);
    } else {
        o.push_str("null");
    }
    match view.and_then(|v| v.slot.as_ref()) {
        Some(s) => {
            o.push_str(&format!(
                ",\"bus_slot\":{},\"bus_generation\":{},\"running\":{},\"bus_name\":",
                s.slot, s.generation, s.running
            ));
            json_str(o, &s.name);
            o.push_str(",\"bus_version\":");
            json_str(o, &s.version);
        }
        None => o.push_str(",\"bus_slot\":null,\"bus_generation\":null,\"running\":false"),
    }
    let active = row.state == bus::MODULE_ACTIVE && view.is_some_and(|v| v.is_live());
    o.push_str(&format!(",\"active\":{active}"));
}
