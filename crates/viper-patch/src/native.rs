//! Native DLLs in the `mods` folder: files that are not VIper mods at all.
//!
//! A VIper mod has no entry point and exports `VIPER_LINK`. A native mod (a LARP/LARPcity mod, an
//! `.asi` plugin host, a proxy DLL) is an ordinary DLL with a `DllMain` that some other loader
//! calls `LoadLibrary` on. Players sometimes drop one into the game's `mods` folder; linking it
//! can only fail, so the patcher leaves it out and says where it belongs instead of refusing to
//! start the game. Anything that claims to be a VIper mod (it exports `VIPER_LINK`) or has no entry
//! point is still linked, so a broken VIper mod keeps failing loudly.

use std::path::{Path, PathBuf};

use crate::pe::Pe;
use viper_layout::LINK_EXPORT;

/// Whether `dll` is a native (non-VIper) DLL: a 64- or 32-bit PE with an entry point and no
/// `VIPER_LINK` export. Unparsable files are not "native": they go on to the patcher, which says
/// what is wrong with them.
pub fn is_native_dll(dll: &[u8]) -> bool {
    if is_pe32(dll) {
        // A 32-bit DLL can't be a VIper mod or a LARP mod; it is somebody else's file.
        return true;
    }
    let Ok(pe) = Pe::parse(dll) else { return false };
    if pe.entry == 0 {
        return false;
    }
    match pe.exports(dll) {
        Ok(exports) => !exports.iter().any(|(name, _)| name == LINK_EXPORT),
        Err(_) => false,
    }
}

/// A 32-bit (PE32) image: MZ, a PE header and optional-header magic 0x10B.
fn is_pe32(b: &[u8]) -> bool {
    let u16_at = |o: usize| b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_at = |o: usize| b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    if u16_at(0) != Some(0x5A4D) {
        return false;
    }
    let Some(nt) = u32_at(0x3C).map(|v| v as usize) else { return false };
    u32_at(nt) == Some(0x0000_4550) && u16_at(nt + 24) == Some(0x10B)
}

/// The native DLLs among `paths` (see [`is_native_dll`]), in the same order.
pub fn native_among(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths
        .iter()
        .filter(|p| std::fs::read(p).is_ok_and(|b| is_native_dll(&b)))
        .cloned()
        .collect()
}

/// The native DLLs in `<game_dir>/mods`, which [`crate::mods::scan`] leaves out.
pub fn in_mods_folder(game_dir: &Path) -> Vec<PathBuf> {
    crate::mods::scan_files(game_dir).map(|p| native_among(&p)).unwrap_or_default()
}

/// One line for the player about the native DLLs `found` in the mods folder, or `None`.
pub fn notice(found: &[PathBuf]) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let names: Vec<String> = found
        .iter()
        .map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned())
        .collect();
    Some(format!(
        "Not VIper mods, left out: {}. LARP/LARPcity mods go in the LARP mods folder \
         (runtimes\\larp\\Larp\\mods, or %LOCALAPPDATA%\\larp\\mods), not in the game's mods folder.",
        names.join(", ")
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A minimal PE image: PE32+ (or PE32), the given entry point, no sections, and optionally an
    /// export directory naming `export`.
    pub(crate) fn tiny_pe(entry: u32, export: Option<&str>, pe32: bool) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0] = b'M';
        b[1] = b'Z';
        let nt = 0x40usize;
        b[0x3C..0x40].copy_from_slice(&(nt as u32).to_le_bytes());
        b[nt..nt + 4].copy_from_slice(b"PE\0\0");
        b[nt + 4..nt + 6].copy_from_slice(&(if pe32 { 0x14Cu16 } else { 0x8664u16 }).to_le_bytes());
        b[nt + 20..nt + 22].copy_from_slice(&0xF0u16.to_le_bytes());
        let opt = nt + 24;
        b[opt..opt + 2].copy_from_slice(&(if pe32 { 0x10Bu16 } else { 0x20Bu16 }).to_le_bytes());
        b[opt + 16..opt + 20].copy_from_slice(&entry.to_le_bytes());
        // Headers cover the whole file, so every RVA below maps to the same file offset.
        b[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
        b[opt + 56..opt + 60].copy_from_slice(&0x400u32.to_le_bytes());
        b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
        if let Some(name) = export {
            // Export directory at 0x200: one function, one name.
            let d = 0x200usize;
            let (funcs, names, ords, name_str) = (0x240u32, 0x250u32, 0x260u32, 0x270u32);
            b[opt + 112..opt + 116].copy_from_slice(&(d as u32).to_le_bytes());
            b[opt + 116..opt + 120].copy_from_slice(&0x40u32.to_le_bytes());
            b[d + 20..d + 24].copy_from_slice(&1u32.to_le_bytes());
            b[d + 24..d + 28].copy_from_slice(&1u32.to_le_bytes());
            b[d + 28..d + 32].copy_from_slice(&funcs.to_le_bytes());
            b[d + 32..d + 36].copy_from_slice(&names.to_le_bytes());
            b[d + 36..d + 40].copy_from_slice(&ords.to_le_bytes());
            b[funcs as usize..funcs as usize + 4].copy_from_slice(&0x300u32.to_le_bytes());
            b[names as usize..names as usize + 4].copy_from_slice(&name_str.to_le_bytes());
            let s = name_str as usize;
            b[s..s + name.len()].copy_from_slice(name.as_bytes());
        }
        b
    }

    #[test]
    fn a_dll_with_an_entry_point_and_no_link_block_is_native() {
        assert!(is_native_dll(&tiny_pe(0x1000, None, false)));
        assert!(is_native_dll(&tiny_pe(0x1000, Some("InitializeASI"), false)));
    }

    #[test]
    fn anything_that_looks_like_a_viper_mod_is_not_native() {
        // No entry point: a VIper mod (maybe a broken one, which the patcher reports).
        assert!(!is_native_dll(&tiny_pe(0, None, false)));
        // Exports VIPER_LINK, even with an entry point by mistake: the patcher says what is wrong.
        assert!(!is_native_dll(&tiny_pe(0x1000, Some(LINK_EXPORT), false)));
        // Not a PE at all.
        assert!(!is_native_dll(b"x"));
        assert!(!is_native_dll(b""));
    }

    #[test]
    fn a_32_bit_dll_is_native() {
        assert!(is_native_dll(&tiny_pe(0x1000, None, true)));
    }

    #[test]
    fn scan_leaves_native_dlls_out_and_in_mods_folder_lists_them() {
        let d = std::env::temp_dir().join(format!("viper-native-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let m = crate::mods::dir(&d);
        std::fs::create_dir_all(&m).unwrap();
        std::fs::write(m.join("a_viper_mod.dll"), b"a").unwrap();
        std::fs::write(m.join("ViceHook.dll"), tiny_pe(0x1000, None, false)).unwrap();
        let names: Vec<_> = crate::mods::scan(&d).unwrap().into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["a_viper_mod"]);
        assert_eq!(in_mods_folder(&d), [m.join("ViceHook.dll")]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_notice_names_the_files_and_where_they_go() {
        assert_eq!(notice(&[]), None);
        let n = notice(&[PathBuf::from(r"C:\Game\mods\ViceHook.dll")]).unwrap();
        assert!(n.contains("ViceHook.dll"));
        assert!(n.contains("larp"));
    }
}
