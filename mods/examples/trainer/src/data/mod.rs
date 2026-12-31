//! Compact zero-relocation static catalogs and hash/search utilities for viper-trainer.

pub mod peds;
pub mod pois;
pub mod props;
pub mod scenarios;
pub mod story;
pub mod vehicles;
pub mod wardrobe;

#[inline]
pub fn slice(blob: &'static str, off: u32, len: usize) -> &'static str {
    let start = off as usize;
    let end = start.saturating_add(len).min(blob.len());
    if start <= end && blob.is_char_boundary(start) && blob.is_char_boundary(end) {
        &blob[start..end]
    } else {
        ""
    }
}

/// ASCII case-insensitive substring check without heap allocation.
pub fn ci_contains(hay: &str, needle: &str) -> bool {
    let n = needle.trim().as_bytes();
    if n.is_empty() {
        return true;
    }
    let h = hay.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    for i in 0..=(h.len() - n.len()) {
        let mut ok = true;
        for j in 0..n.len() {
            if h[i + j].to_ascii_lowercase() != n[j].to_ascii_lowercase() {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    false
}

/// Case-insensitive ASCII 64-bit MurmurHash3_x64_128 (seed 0, low 64 bits),
/// matching GTA VI 1.0.2.1 `CModelInfo::GetBaseModelInfoFromHashKey`.
pub fn model_hash64(text: &str) -> u64 {
    const C1: u64 = 0x87c3_7b91_1142_53d5;
    const C2: u64 = 0x4cf5_ad43_2745_937f;

    #[inline]
    fn fmix64(mut k: u64) -> u64 {
        k ^= k >> 33;
        k = k.wrapping_mul(0xff51_afd7_ed55_8ccd);
        k ^= k >> 33;
        k = k.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        k ^ (k >> 33)
    }

    let bytes = text.as_bytes();
    let len = bytes.len();
    let nblocks = len / 16;
    let mut h1: u64 = 0;
    let mut h2: u64 = 0;

    for i in 0..nblocks {
        let base = i * 16;
        let mut k1: u64 = 0;
        let mut k2: u64 = 0;
        for b in 0..8 {
            k1 |= (bytes[base + b].to_ascii_lowercase() as u64) << (b * 8);
            k2 |= (bytes[base + 8 + b].to_ascii_lowercase() as u64) << (b * 8);
        }
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1.rotate_left(27).wrapping_add(h2).wrapping_mul(5).wrapping_add(0x52dc_e729);

        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2.rotate_left(31).wrapping_add(h1).wrapping_mul(5).wrapping_add(0x3849_5ab5);
    }

    let tail = nblocks * 16;
    let mut k1: u64 = 0;
    let mut k2: u64 = 0;
    let rem = len & 15;
    if rem >= 15 { k2 ^= (bytes[tail + 14].to_ascii_lowercase() as u64) << 48; }
    if rem >= 14 { k2 ^= (bytes[tail + 13].to_ascii_lowercase() as u64) << 40; }
    if rem >= 13 { k2 ^= (bytes[tail + 12].to_ascii_lowercase() as u64) << 32; }
    if rem >= 12 { k2 ^= (bytes[tail + 11].to_ascii_lowercase() as u64) << 24; }
    if rem >= 11 { k2 ^= (bytes[tail + 10].to_ascii_lowercase() as u64) << 16; }
    if rem >= 10 { k2 ^= (bytes[tail + 9].to_ascii_lowercase() as u64) << 8; }
    if rem >= 9 {
        k2 ^= bytes[tail + 8].to_ascii_lowercase() as u64;
        k2 = k2.wrapping_mul(C2).rotate_left(33).wrapping_mul(C1);
        h2 ^= k2;
    }
    if rem >= 8 { k1 ^= (bytes[tail + 7].to_ascii_lowercase() as u64) << 56; }
    if rem >= 7 { k1 ^= (bytes[tail + 6].to_ascii_lowercase() as u64) << 48; }
    if rem >= 6 { k1 ^= (bytes[tail + 5].to_ascii_lowercase() as u64) << 40; }
    if rem >= 5 { k1 ^= (bytes[tail + 4].to_ascii_lowercase() as u64) << 32; }
    if rem >= 4 { k1 ^= (bytes[tail + 3].to_ascii_lowercase() as u64) << 24; }
    if rem >= 3 { k1 ^= (bytes[tail + 2].to_ascii_lowercase() as u64) << 16; }
    if rem >= 2 { k1 ^= (bytes[tail + 1].to_ascii_lowercase() as u64) << 8; }
    if rem >= 1 {
        k1 ^= bytes[tail].to_ascii_lowercase() as u64;
        k1 = k1.wrapping_mul(C1).rotate_left(31).wrapping_mul(C2);
        h1 ^= k1;
    }

    h1 ^= len as u64;
    h2 ^= len as u64;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix64(h1);
    h2 = fmix64(h2);
    h1.wrapping_add(h2)
}

/// Parses `0xHEX` (64-bit) or decimal u64, otherwise hashes the ASCII name with `model_hash64`.
pub fn parse_model_or_name(raw: &str) -> Option<(u64, &str)> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        let clean = hex.trim();
        let mut acc: u64 = 0;
        let mut any = false;
        for b in clean.bytes() {
            if b == b'_' {
                continue;
            }
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u64,
                b'a'..=b'f' => (b - b'a' + 10) as u64,
                b'A'..=b'F' => (b - b'A' + 10) as u64,
                _ => return None,
            };
            acc = acc.checked_mul(16)?.checked_add(d)?;
            any = true;
        }
        return (any && acc != 0).then_some((acc, t));
    }
    let h = model_hash64(t);
    (h != 0).then_some((h, t))
}

/// Parses `0xHEX` (32-bit) or hashes the ASCII name with `viper::hash::joaat`.
pub fn parse_u32_or_joaat(raw: &str) -> Option<u32> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        let val = u32::from_str_radix(&hex.replace('_', ""), 16).ok()?;
        return (val != 0).then_some(val);
    }
    let h = viper::hash::joaat(t);
    (h != 0).then_some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The name tables are one string each, written over many source lines with `\` line
    /// continuations; a continuation drops the next line's leading spaces, so a line that starts
    /// with one shifted every later name (0.3.5 and before: "BoogieBoard 01A", ~94 bytes short).
    #[test]
    fn prop_names_are_where_the_records_say() {
        let name = |h: u64| props::PROPS.iter().find(|p| p.hash == h).map(|p| p.name());
        assert_eq!(name(0xC257_D190_5371_4394), Some("Baits 01A"));
        assert_eq!(name(0xD876_E4DA_700C_A52D), Some("Boogie Board 01A"));
        assert_eq!(name(0x064B_BD98_A2FD_E649), Some("Buoy Dock 01A Norope"));
        assert_eq!(name(0xCF5D_38E7_0F89_078E), Some("Wreck Sedan Stanierg2 01A"));
        for p in props::PROPS.iter() {
            let n = p.name();
            assert!(!n.is_empty() && !n.starts_with(' '), "{:#x}: {n:?}", p.hash);
        }
    }

    /// The same for every other name table: no empty or space-led names (a shifted table cuts
    /// names mid-word and runs the last ones past its end).
    #[test]
    fn other_name_tables_line_up() {
        fn ok(n: &str) -> bool {
            !n.is_empty() && !n.starts_with(' ')
        }
        assert!(peds::PED_CATALOG.iter().all(|r| ok(r.name())));
        assert!(pois::WORLD_POIS.iter().all(|r| ok(r.name())));
        assert!(scenarios::SCENARIOS.iter().all(|r| ok(r.name())));
        assert!(scenarios::ANIM_PRESETS.iter().all(|r| ok(r.name())));
        assert!(vehicles::BASE_VEHICLES.iter().all(|r| ok(r.name())));
        assert!(vehicles::VEH_PRESETS.iter().all(|r| ok(r.name())));
        // Some wardrobe items have no name of their own.
        assert!(wardrobe::WARDROBE_ITEMS.iter().all(|r| !r.name().starts_with(' ')));
    }
}
