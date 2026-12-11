//! Microsoft D3D12 Agility SDK support for Windows 10 and older Windows 11 builds.
//!
//! Adapted from `apps/victory/src/main.rs` and `scripts/get-d3d12.ps1` in
//! https://github.com/trustno1-coder/VIctory-NVIDIA (GPL-3.0-or-later).
//!
//! Windows 10's inbox Direct3D 12 runtime stops at Shader Model 6.5 and rejects root signatures
//! using `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED | SAMPLER_HEAP_DIRECTLY_INDEXED` (`0xc01`) with
//! `0x80070057`. Exporting `D3D12SDKVersion` + `D3D12SDKPath` and placing Microsoft's signed
//! `D3D12Core.dll` (1.614.1) in `D3D12\` beside `viper.exe` lets Windows load Shader Model 6.6
//! automatically when its inbox runtime is older.

use std::ffi::c_char;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Required Agility SDK version (Microsoft.Direct3D.D3D12 1.614.1).
const TARGET_SDK_VERSION: u32 = 614;
const NUGET_VERSION: &str = "1.614.1";
const NUGET_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.614.1/microsoft.direct3d.d3d12.1.614.1.nupkg";
const NUGET_SHA256: &str =
    "9880aa91602dd51dd6cf7911a2bca7a2323513b15338573cde014b3356eeaff2";
const CORE_DLL_SHA256: &str =
    "8a23d826b25b4329522ff451cb52b7f2b34d7f2913cfeb878371ce8bd765fe2d";
const MAX_NUPKG_BYTES: u64 = 64 << 20;

/// Exported by `build.rs` (`/EXPORT:D3D12SDKVersion,DATA`). Written by [`match_d3d12_core`]
/// before `default_emulator.dll` (and therefore `d3d12.dll`) is loaded.
#[no_mangle]
#[used]
#[allow(non_upper_case_globals)]
pub static D3D12SDKVersion: AtomicU32 = AtomicU32::new(TARGET_SDK_VERSION);

/// `D3D12SDKPath`'s value: a pointer to a NUL-terminated C string.
#[repr(transparent)]
pub struct SdkPath(*const c_char);
// SAFETY: points to a static string literal, never mutated.
unsafe impl Sync for SdkPath {}

/// Exported by `build.rs` (`/EXPORT:D3D12SDKPath,DATA`).
#[no_mangle]
#[used]
#[allow(non_upper_case_globals)]
pub static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr());

/// Agility SDK version of a `D3D12Core.dll` (`1.<sdk>.<patch>.0`), read from `VS_FIXEDFILEINFO`.
fn agility_version(dll: &[u8]) -> Option<u32> {
    let sig = 0xFEEF_04BD_u32.to_le_bytes();
    let at = dll.windows(4).position(|w| w == sig)?;
    let most = u32::from_le_bytes(dll.get(at + 8..at + 12)?.try_into().ok()?);
    let (major, minor) = (most >> 16, most & 0xffff);
    (major == 1 && minor >= 600).then_some(minor)
}

/// `D3D12SDKVersion` exported by a PE32+ `D3D12Core.dll` (such as `System32\D3D12Core.dll`).
fn exported_sdk_version(dll: &[u8]) -> Option<u32> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(dll.get(at..at + 2)?.try_into().ok()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(dll.get(at..at + 4)?.try_into().ok()?));
    let pe = u32_at(0x3c)? as usize;
    (dll.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
    let sections = usize::from(u16_at(pe + 6)?);
    let optional = pe + 24;
    let table = optional + usize::from(u16_at(pe + 20)?);
    (u16_at(optional)? == 0x20b).then_some(())?;
    let offset = |rva: u32| -> Option<usize> {
        (0..sections).find_map(|i| {
            let s = table + i * 40;
            let (size, va, raw_size, raw) = (
                u32_at(s + 8)?,
                u32_at(s + 12)?,
                u32_at(s + 16)?,
                u32_at(s + 20)?,
            );
            (va <= rva && rva < va + size.max(raw_size)).then(|| (rva - va + raw) as usize)
        })
    };
    let exports = offset(u32_at(optional + 112)?)?;
    let count = u32_at(exports + 24)? as usize;
    let functions_at = offset(u32_at(exports + 28)?)?;
    let names_at = offset(u32_at(exports + 32)?)?;
    let ordinals_at = offset(u32_at(exports + 36)?)?;
    (0..count).find_map(|i| {
        let name = offset(u32_at(names_at + 4 * i)?)?;
        if dll.get(name..name + 16)? != b"D3D12SDKVersion\0" {
            return None;
        }
        let ordinal = usize::from(u16_at(ordinals_at + 2 * i)?);
        u32_at(offset(u32_at(functions_at + 4 * ordinal)?)?)
    })
}

/// The inbox `D3D12SDKVersion` in `System32\D3D12Core.dll`, capped at [`TARGET_SDK_VERSION`]
/// (or `4` when absent, e.g. Windows 10).
fn os_runtime() -> u32 {
    let system = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(system.join("System32").join("D3D12Core.dll"))
        .ok()
        .and_then(|dll| exported_sdk_version(&dll))
        .map_or(4, |v| v.min(TARGET_SDK_VERSION))
}

/// Sets `D3D12SDKVersion` to match `D3D12\D3D12Core.dll` beside `viper.exe` when present, or
/// Windows' inbox runtime otherwise. Must be called before `d3d12.dll` is loaded.
pub fn match_d3d12_core() {
    let Some(core) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("D3D12").join("D3D12Core.dll")))
    else {
        return;
    };
    let Ok(bytes) = std::fs::read(&core) else {
        D3D12SDKVersion.store(os_runtime(), Relaxed);
        return;
    };
    match agility_version(&bytes) {
        Some(v) => {
            D3D12SDKVersion.store(v, Relaxed);
        }
        None => {
            D3D12SDKVersion.store(os_runtime(), Relaxed);
            println!(
                "{} is not a valid D3D12 Agility SDK runtime; using Windows' inbox D3D12",
                core.display()
            );
        }
    }
}

/// Whether this machine needs `D3D12\D3D12Core.dll` beside `viper.exe` (Windows' inbox D3D12
/// runtime is older than Agility SDK 1.614 and no local `D3D12Core.dll` is installed yet).
pub fn needs_agility_sdk(program_dir: &Path) -> bool {
    let core = program_dir.join("D3D12").join("D3D12Core.dll");
    if core.is_file() {
        return false;
    }
    os_runtime() < TARGET_SDK_VERSION
}

/// Downloads Microsoft's signed D3D12 Agility SDK (`1.614.1`) from NuGet, verifies its SHA-256
/// hashes, extracts `D3D12\D3D12Core.dll` (and license) beside `viper.exe`, and updates
/// `D3D12SDKVersion`.
pub fn ensure_agility_sdk(program_dir: &Path, status: &dyn Fn(&str)) -> Result<(), String> {
    if !needs_agility_sdk(program_dir) {
        return Ok(());
    }
    let dir = program_dir.join("D3D12");
    let target = dir.join("D3D12Core.dll");

    status(&tr!("native.d3d12.downloading"));
    println!("downloading Microsoft.Direct3D.D3D12 {NUGET_VERSION} from {NUGET_URL}");
    let pkg = viper_patch::fetch::get(NUGET_URL, MAX_NUPKG_BYTES)
        .map_err(|e| tr!("native.d3d12.downloadFailed", error = e))?;
    let pkg_hash = viper_patch::signed::sha256_hex(&pkg);
    if pkg_hash != NUGET_SHA256 {
        return Err(tr!("native.d3d12.packageHashMismatch", hash = pkg_hash));
    }

    let mut archive = zip::ZipArchive::new(Cursor::new(pkg))
        .map_err(|e| tr!("native.d3d12.invalidPackage", error = e))?;

    let mut dll_bytes = Vec::new();
    {
        let mut entry = archive
            .by_name("build/native/bin/x64/D3D12Core.dll")
            .map_err(|e| tr!("native.d3d12.packageMissingDll", error = e))?;
        entry
            .read_to_end(&mut dll_bytes)
            .map_err(|e| tr!("native.d3d12.readDllFailed", error = e))?;
    }
    let dll_hash = viper_patch::signed::sha256_hex(&dll_bytes);
    if dll_hash != CORE_DLL_SHA256 {
        return Err(tr!("native.d3d12.dllHashMismatch", hash = dll_hash));
    }

    std::fs::create_dir_all(&dir)
        .map_err(|e| tr!("native.d3d12.cannotCreate", path = dir.display(), error = e))?;
    viper_patch::fetch::write_atomic(&target, &dll_bytes)?;
    if let Ok(mut lic) = archive.by_name("LICENSE.txt") {
        let mut lic_bytes = Vec::new();
        if lic.read_to_end(&mut lic_bytes).is_ok() {
            let _ = viper_patch::fetch::write_atomic(&dir.join("microsoft-d3d12-license.txt"), &lic_bytes);
        }
    }

    match_d3d12_core();
    println!(
        "installed D3D12 Agility SDK {NUGET_VERSION} to {} ({} bytes)",
        target.display(),
        dll_bytes.len()
    );
    Ok(())
}
