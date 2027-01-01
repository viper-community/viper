//! Active-module verification: which build of which mod is actually mapped and running.
//!
//! The loader that maps a mod (`viper_core.dll` for the mods folder, the hot-reload host for the
//! `hotreload` folder) publishes a receipt for every image in the shared bus: the SHA-256 of the
//! exact bytes of the file the system loader mapped, the SHA-256 and file identity of the source
//! file it was copied from, the image base / size / PE timestamp of the mapping, and its own slot
//! and generation. A replaced or unloaded image's receipt is marked retired: its code may still be
//! mapped, but nothing runs it. Each receipt is bound, at read time, to the bus slot whose call
//! entry lies inside the image, so the bus slot and generation can't go stale.
//!
//! ```ignore
//! let me = g.active_module().ok_or(Error::NotFound)?;
//! viper::log!("running {} gen {} sha256 {}", me.file, me.generation, me.sha256_hex());
//! if !g.is_active_generation() {
//!     return Ok(()); // a retired copy: stop doing work
//! }
//! ```
//!
//! Receipts are read-only and in-process: any code in the game process can write the bus, so
//! they prove what VIper's loaders mapped, not that nothing else patched memory since. An external
//! verifier gets the same receipts (with full file paths) from the overlay pipe:
//! `{"type":"list_mods"}` on `\\.\pipe\VIperCore-<pid>` (see `docs/interfaces.md`).

use alloc::string::String;
use alloc::vec::Vec;

use viper_rt::bus::{self, ModuleView};

use crate::Game;

/// A file's identity on its volume, as Windows reports it (`GetFileInformationByHandle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    pub volume_serial: u32,
    pub file_index: u64,
    pub size: u64,
    /// Last write time, a Windows `FILETIME` (100 ns intervals since 1601).
    pub last_write: u64,
}

impl From<bus::FileId> for FileIdentity {
    fn from(f: bus::FileId) -> Self {
        Self {
            volume_serial: f.volume_serial,
            file_index: f.file_index,
            size: f.size,
            last_write: f.last_write,
        }
    }
}

/// Which loader mapped an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModuleLoader {
    /// `viper_core.dll`, from the mods folder.
    Core,
    /// The hot-reload host, from the `hotreload` folder.
    HotReload,
    Unknown(u8),
}

/// A receipt for one mapped mod image, bound to its live bus slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveModuleInfo {
    /// The mod's package name on the bus (empty when no bus slot is bound to the image).
    pub name: String,
    /// The mod's version on the bus (empty when unbound).
    pub version: String,
    /// The source file's name (`viper_trainer.dll`).
    pub file: String,
    /// The mapped copy's file name (in VIper's cache, or the hot-reload folder).
    pub loaded_file: String,
    pub loader: ModuleLoader,
    /// The loader's slot for the mod.
    pub loader_slot: u16,
    /// The loader's generation for that slot (1, then +1 per hot replace).
    pub loader_generation: u32,
    /// The bus slot whose call entry lies inside this image, if any.
    pub bus_slot: Option<u16>,
    /// That bus slot's generation (0 when unbound).
    pub generation: u32,
    /// The bound mod has had a hook call within the last 5 s.
    pub running: bool,
    /// The loader unloaded or replaced this image (a stale mapping).
    pub retired: bool,
    pub image_base: u64,
    pub image_size: u32,
    pub pe_timestamp: u32,
    /// The mapped file's size in bytes.
    pub file_size: u64,
    /// SHA-256 of the exact bytes of the file the system loader mapped.
    pub sha256: [u8; 32],
    /// SHA-256 of the source file, as read when the copy was made.
    pub source_sha256: [u8; 32],
    /// `sha256 == source_sha256`.
    pub source_matches: bool,
    /// The hashed bytes were read through a handle that kept the file from being written, deleted
    /// or renamed from before the mapping until after.
    pub locked_read: bool,
    /// The mapping's `SizeOfImage` / `TimeDateStamp` equal the hashed file's.
    pub headers_match: bool,
    pub source_id: Option<FileIdentity>,
    pub loaded_id: Option<FileIdentity>,
    /// Unique per game process, increasing.
    pub receipt_id: u64,
    /// SHA-256 over the receipt's identity fields (see `viper_rt::bus::receipt_binding`).
    pub binding: [u8; 32],
    /// [`ActiveModuleInfo::binding`] matches the fields.
    pub binding_ok: bool,
    /// When it was mapped / retired (ms, the [`Game::now_ms`] clock; 0 = not retired).
    pub loaded_at_ms: u64,
    pub retired_at_ms: u64,
}

impl ActiveModuleInfo {
    fn from_view(v: &ModuleView) -> Self {
        let r = &v.row;
        let slot = v.slot.as_ref();
        Self {
            name: slot.map(|s| s.name.clone()).unwrap_or_default(),
            version: slot.map(|s| s.version.clone()).unwrap_or_default(),
            file: r.source_name().into(),
            loaded_file: r.loaded_name().into(),
            loader: match r.loader {
                bus::MODULE_LOADER_CORE => ModuleLoader::Core,
                bus::MODULE_LOADER_HOT => ModuleLoader::HotReload,
                n => ModuleLoader::Unknown(n),
            },
            loader_slot: r.loader_slot,
            loader_generation: r.loader_generation,
            bus_slot: slot.map(|s| s.slot),
            generation: slot.map_or(0, |s| s.generation),
            running: slot.is_some_and(|s| s.running),
            retired: r.state == bus::MODULE_RETIRED,
            image_base: r.image_base,
            image_size: r.image_size,
            pe_timestamp: r.pe_timestamp,
            file_size: r.file_size,
            sha256: r.sha256,
            source_sha256: r.source_sha256,
            source_matches: r.flags & bus::MODULE_FLAG_SOURCE_MATCHES != 0,
            locked_read: r.flags & bus::MODULE_FLAG_LOCKED_READ != 0,
            headers_match: r.flags & bus::MODULE_FLAG_HEADERS_MATCH != 0,
            source_id: (r.flags & bus::MODULE_FLAG_SOURCE_ID != 0).then(|| r.source_id.into()),
            loaded_id: (r.flags & bus::MODULE_FLAG_LOADED_ID != 0).then(|| r.loaded_id.into()),
            receipt_id: r.receipt_id,
            binding: r.binding,
            binding_ok: r.binding_ok(),
            loaded_at_ms: r.loaded_at_ms,
            retired_at_ms: r.retired_at_ms,
        }
    }

    /// [`ActiveModuleInfo::sha256`] as lower-case hex.
    pub fn sha256_hex(&self) -> String {
        viper_rt::sha256::hex(&self.sha256)
    }

    /// The content hash of the mapped file, `"sha256:<hex>"`.
    pub fn content_hash(&self) -> String {
        alloc::format!("sha256:{}", self.sha256_hex())
    }

    /// Not retired, bound to a bus slot, and that mod is running.
    pub fn is_active(&self) -> bool {
        !self.retired && self.bus_slot.is_some() && self.running
    }

    /// Whether `addr` lies inside this image.
    pub fn contains(&self, addr: usize) -> bool {
        let a = addr as u64;
        self.image_base != 0 && a >= self.image_base && a - self.image_base < self.image_size as u64
    }
}

/// An address inside this mod's own image.
#[inline(never)]
fn here() -> usize {
    here as fn() -> usize as usize
}

impl Game<'_> {
    /// The receipt of this mod's own image (the build actually running this code). `None` when no
    /// loader published one (no bus, or a loader from before receipts).
    pub fn active_module(&self) -> Option<ActiveModuleInfo> {
        let s = self.state().borrow();
        let b = s.events.bus.as_ref()?;
        b.module_containing(here(), viper_rt::sys::now_ms())
            .map(|v| ActiveModuleInfo::from_view(&v))
    }

    /// Every receipt in the game process, oldest first: every mod image VIper mapped, the retired
    /// ones included (check [`ActiveModuleInfo::retired`]).
    pub fn active_modules(&self) -> Vec<ActiveModuleInfo> {
        let s = self.state().borrow();
        let Some(b) = s.events.bus.as_ref() else { return Vec::new() };
        b.modules(viper_rt::sys::now_ms()).iter().map(ActiveModuleInfo::from_view).collect()
    }

    /// Whether this copy of the mod is the live generation: its receipt is not retired, and the bus
    /// slot this mod registered is still bound to this image (no newer copy took it over). `false`
    /// without a receipt.
    pub fn is_active_generation(&self) -> bool {
        let s = self.state().borrow();
        let Some(b) = s.events.bus.as_ref() else { return false };
        let Some(v) = b.module_containing(here(), viper_rt::sys::now_ms()) else {
            return false;
        };
        v.row.state == bus::MODULE_ACTIVE && v.slot.is_some_and(|sl| Some(sl.slot as usize) == b.me)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_to_info() {
        let bytes = [7u8; 64];
        let mut row = bus::ModuleFacts {
            loader: bus::MODULE_LOADER_CORE,
            loader_slot: 3,
            loader_generation: 2,
            image_base: 0x1_8000_0000,
            mapped: (0x4000, 0x1234),
            loaded_bytes: &bytes,
            source_bytes: &bytes,
            locked_read: true,
            source_id: Some(bus::FileId {
                volume_serial: 1,
                _pad: 0,
                file_index: 2,
                size: 64,
                last_write: 3,
            }),
            loaded_id: None,
            source_name: "mod_a.dll",
            loaded_name: "abc_g2_mod_a.dll",
            now_ms: 50,
        }
        .row();
        row.state = bus::MODULE_ACTIVE;
        row.receipt_id = 9;
        row.binding = bus::receipt_binding(&row);
        let slot = bus::SlotBinding {
            slot: 4,
            generation: 5,
            name: "mod_a".into(),
            version: "1.2".into(),
            running: true,
        };
        let info = ActiveModuleInfo::from_view(&ModuleView { row, slot: Some(slot) });
        assert_eq!(
            (info.name.as_str(), info.file.as_str(), info.loaded_file.as_str()),
            ("mod_a", "mod_a.dll", "abc_g2_mod_a.dll")
        );
        assert_eq!(
            (info.bus_slot, info.generation, info.loader_slot, info.loader_generation),
            (Some(4), 5, 3, 2)
        );
        assert_eq!(info.loader, ModuleLoader::Core);
        assert!(info.is_active() && info.binding_ok && info.source_matches && info.locked_read);
        assert!(!info.headers_match, "the bytes are no PE");
        assert_eq!(info.source_id.map(|f| f.file_index), Some(2));
        assert_eq!(info.loaded_id, None);
        assert_eq!(info.sha256, viper_rt::sha256::sha256(&bytes));
        assert_eq!(info.content_hash(), alloc::format!("sha256:{}", info.sha256_hex()));
        assert!(info.contains(0x1_8000_3FFF) && !info.contains(0x1_8000_4000));

        let mut retired = row;
        retired.state = bus::MODULE_RETIRED;
        let info = ActiveModuleInfo::from_view(&ModuleView { row: retired, slot: None });
        assert!(info.retired && !info.is_active() && info.binding_ok, "retiring keeps the binding");
        assert_eq!((info.bus_slot, info.generation, info.name.as_str()), (None, 0, ""));
    }
}
