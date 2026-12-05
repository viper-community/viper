//! Reads the game's own clothing catalogue and the names of its entries.
//!
//! Two hash tables list the pieces and the ready-made outfits; a third maps name hashes to names.
//! Before anything is read, the instructions that load each
//! table are compared with the expected bytes, and every pointer is checked with the OS first.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use viper_rt::engine::rd;
use viper_rt::link::game_addr;
use viper_rt::sys;

use crate::words;

const NAMES: u32 = 0x099F_ED10;
const PIECES: u32 = 0x0AB5_66C0;
const OUTFITS: u32 = 0x0AB5_6730;
/// Instructions `mov reg, [rip+table]` that prove each address.
const SITES: [(u32, [u8; 7]); 5] = [
    (0x011D_6061, [0x0f, 0xb7, 0x15, 0x98, 0x07, 0x98, 0x09]),
    (0x011D_606D, [0x4c, 0x8b, 0x05, 0x84, 0x07, 0x98, 0x09]),
    (0x041A_8CA2, [0x48, 0x8b, 0x0d, 0x67, 0x60, 0x85, 0x05]),
    (0x03E4_6589, [0x48, 0x8b, 0x35, 0x30, 0x01, 0xd1, 0x06]),
    (0x03E4_65F9, [0x48, 0x8b, 0x35, 0x30, 0x01, 0xd1, 0x06]),
];

/// The kinds of pieces, sorted by hash (40 bytes each), and their count (`u16`). A kind's flag
/// byte says the game keeps it through every change of clothes: hair, skin, body parts.
const KINDS: u32 = 0x0AB5_67F8;
const KIND_SIZE: usize = 40;
const KIND_KEPT: usize = 0x20;
const PIECE_KIND: usize = 0x18;

const PIECE_SIZE: usize = 0x58;
const OUTFIT_SIZE: usize = 0x50;
const PARENT: usize = 0x04;
const VARIANT_COUNT: usize = 0x0C;
const VARIANTS: usize = 0x10;
const VARIANT_SIZE: usize = 0xB8;
const VARIANT_MODEL: usize = 8;
const HIDES: usize = 0x60;
const HIDE_COUNT: usize = 0x68;
const HIDE_SIZE: usize = 36;
const PROPS: usize = 0x30;
const PROP_COUNT: usize = 0x38;
/// The property that names a piece's default variant, and the game's usual variant.
const PROP_DEFAULT: u32 = 0x1C65_C1AA;
const USUAL_VARIANT: u32 = 0x44E2_1C90;
const OUTFIT_COUNT: usize = 0x3C;
const OUTFIT_ITEMS: usize = 0x40;

/// Checked reads; remembers the last memory region so most reads cost nothing.
#[derive(Default)]
struct Mem {
    lo: usize,
    hi: usize,
}

impl Mem {
    fn ok(&mut self, at: usize, len: usize) -> bool {
        if !(0x1_0000..0x7FFF_FFFE_0000).contains(&at) {
            return false;
        }
        let end = at + len;
        let mut p = at;
        while p < end {
            if !(self.lo..self.hi).contains(&p) {
                match sys::query(p) {
                    Some(r) if r.readable() => (self.lo, self.hi) = (r.base, r.base + r.size),
                    _ => return false,
                }
            }
            if self.hi <= p {
                return false;
            }
            p = self.hi;
        }
        true
    }

    fn get<T: Copy>(&mut self, at: usize) -> Option<T> {
        // SAFETY: the range was just checked to be committed and readable.
        self.ok(at, core::mem::size_of::<T>()).then(|| unsafe { rd(at) })
    }

    fn text(&mut self, at: usize) -> Option<String> {
        let mut s = String::new();
        for i in 0..96 {
            match self.get::<u8>(at + i)? {
                0 => return (!s.is_empty()).then_some(s),
                c @ 0x20..=0x7e => s.push(c as char),
                _ => return None,
            }
        }
        None
    }
}

/// The game's name hash (lower case, `\` as `/`).
pub fn name_hash(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        let c = match b {
            b'A'..=b'Z' => b + 32,
            b'\\' => b'/',
            c => c,
        };
        h = h.wrapping_add(c as u32).wrapping_mul(0x401);
        h ^= h >> 6;
    }
    h = h.wrapping_mul(9);
    (h ^ (h >> 11)).wrapping_mul(0x8001)
}

#[derive(Clone)]
pub struct Raw {
    pub hash: u32,
    pub name: String,
    /// The first one is the default.
    pub variants: Vec<u32>,
    pub kind: u32,
    /// Part of the body: hair, skin and the like.
    pub body: bool,
    /// Color, material, style: hashes the mod has a word for.
    pub look: Vec<u32>,
}

pub struct RawOutfit {
    pub hash: u32,
    pub name: String,
    /// `(piece, variant)`.
    pub items: Vec<(u32, u32)>,
}

pub struct Found {
    pub kind_names: BTreeMap<u32, String>,
    pub pieces: Vec<Raw>,
    pub outfits: Vec<RawOutfit>,
    pub variant_names: BTreeMap<u32, String>,
    /// Pieces without a name.
    pub unnamed: Vec<Raw>,
}

/// `hash -> record address` of every entry.
fn table(m: &mut Mem, global: u32, size: usize) -> Option<BTreeMap<u32, usize>> {
    let t: usize = m.get(game_addr(global))?;
    if m.get::<u8>(t + 0x28)? != 1 {
        return None;
    }
    let records: usize = m.get(t + 0x10)?;
    let n = (m.get::<u32>(t + 0x18)? & 0x0FFF_FFFF) as usize;
    let groups: usize = m.get(t + 0x20)?;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return None;
    }
    let mut out = BTreeMap::new();
    for g in 0..n {
        let base = groups + g * 0xD0;
        let ctrl: [u8; 16] = m.get(base)?;
        for (i, c) in ctrl.iter().enumerate() {
            if *c >= 0x80 {
                continue;
            }
            let [hash, index]: [u32; 2] = m.get(base + 0x10 + 12 * i)?;
            let rec = records + index as usize * size;
            if (index as usize) < n * 16 && m.get::<u32>(rec) == Some(hash) {
                out.insert(hash, rec);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Every kind and whether the game keeps it on through a change of clothes.
fn kinds(m: &mut Mem) -> Option<BTreeMap<u32, bool>> {
    let list: usize = m.get(game_addr(KINDS))?;
    let n = m.get::<u16>(game_addr(KINDS) + 8)? as usize;
    if n == 0 || n > 0x4000 {
        return None;
    }
    (0..n).map(|i| Some((m.get::<u32>(list + i * KIND_SIZE)?, m.get::<u8>(list + i * KIND_SIZE + KIND_KEPT)? != 0))).collect()
}

/// The piece's kind: its own, or the one it inherits.
fn kind_of(m: &mut Mem, pieces: &BTreeMap<u32, usize>, rec: usize) -> u32 {
    let mut at = Some(rec);
    for _ in 0..8 {
        let Some(r) = at else { break };
        match m.get::<u32>(r + PIECE_KIND) {
            Some(k) if k != 0 => return k,
            _ => {}
        }
        at = m.get::<u32>(r + PARENT).filter(|h| *h != 0).and_then(|h| pieces.get(&h).copied());
    }
    0
}

/// What the game says about a piece's color, material and style. A piece inherits what it doesn't say.
fn look(m: &mut Mem, pieces: &BTreeMap<u32, usize>, rec: usize) -> Vec<u32> {
    let mut seen: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    let kind = kind_of(m, pieces, rec);
    let mut at = Some(rec);
    for _ in 0..8 {
        let Some(r) = at else { break };
        if kind_of(m, pieces, r) != kind {
            break;
        }
        let props = m.get::<usize>(r + PROPS).unwrap_or(0);
        let n = m.get::<u16>(r + PROP_COUNT).unwrap_or(0) as usize;
        for i in 0..if n <= 64 { n } else { 0 } {
            let q = props + i * 24;
            let Some(key) = m.get::<u32>(q) else { break };
            if !words::PROPS.contains(&key) || seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let values = m.get::<usize>(q + 16).unwrap_or(0);
            for j in 0..m.get::<u32>(q + 12).unwrap_or(0).min(12) as usize {
                let Some(v) = m.get::<u32>(values + 4 * j) else { break };
                if words::find(v).is_some() && !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        at = m.get::<u32>(r + PARENT).filter(|h| *h != 0).and_then(|h| pieces.get(&h).copied());
    }
    out
}

/// Model record: the skeleton, and flags of which one marks children.
const MODEL_RIG: usize = 0x128;
const MODEL_FLAGS: usize = 0x296;
/// The skeletons of grown men and women, and of the two main characters.
const ADULT_RIGS: [u32; 4] = [0xB0EC_E884, 0x3AB4_ABB3, 0xDF83_B9AF, 0xB8BD_4666];

/// Whether a model is surely a grown person.
pub fn is_adult(archetype: usize) -> bool {
    let mut m = Mem::default();
    archetype != 0
        && m.get::<u32>(archetype + MODEL_RIG).is_some_and(|r| ADULT_RIGS.contains(&r))
        && m.get::<u8>(archetype + MODEL_FLAGS).is_some_and(|f| f & 1 == 0)
}

/// Whether a grown person's model is a woman; `None` for others.
pub fn is_female(archetype: usize) -> Option<bool> {
    let rig = Mem::default().get::<u32>(archetype + MODEL_RIG).filter(|_| archetype != 0)?;
    match rig {
        0xB0EC_E884 | 0xB8BD_4666 => Some(false),
        0x3AB4_ABB3 | 0xDF83_B9AF => Some(true),
        _ => None,
    }
}

/// Pieces that only hold what others inherit: the game never shows them.
const TEMPLATES: [u32; 2] = [0x8D68_149D, 0xDC0F_0754];
/// `(kind, style)`: styles collected pieces got from a parent of another kind (see [`variants`]).
const FOREIGN: [(u32, u32); 9] = [
    (0xB8F8_D0AE, 0xE8CD_DF6B),
    (0x777E_C6EF, 0xC895_831D),
    (0x777E_C6EF, 0x50B5_FAFE),
    (0xBF71_8B3A, 0x1206_FAFD),
    (0x2A7A_13A4, 0x6E40_CCF6),
    (0x4E34_7DC1, 0x0CA9_532A),
    (0x8E88_BCDE, 0xDAFF_4881),
    (0x8E88_BCDE, 0x0CA9_532A),
    (0xC8BC_4E01, 0x6E40_CCF6),
];

impl Raw {
    /// Whether the game can show the piece.
    pub fn shows(&self) -> bool {
        !TEMPLATES.contains(&self.hash)
    }

    /// Takes out the styles that are not the piece's own.
    pub fn own_styles(mut self) -> Self {
        let own: Vec<u32> = self.variants.iter().copied().filter(|v| !FOREIGN.contains(&(self.kind, *v))).collect();
        if !own.is_empty() {
            self.variants = own;
        }
        self
    }
}

/// A piece's styles, with those it inherits. A parent may be of another kind (genitals from a lower
/// body): its styles count only if there are no others, as the game doesn't show them on the piece.
fn variants(m: &mut Mem, pieces: &BTreeMap<u32, usize>, rec: usize) -> Vec<u32> {
    let mut all = Vec::new();
    let mut foreign = Vec::new();
    let kind = kind_of(m, pieces, rec);
    let mut default = None;
    let mut at = Some(rec);
    for _ in 0..8 {
        let Some(r) = at else { break };
        let list = if kind_of(m, pieces, r) == kind { &mut all } else { &mut foreign };
        let n = m.get::<u32>(r + VARIANT_COUNT).unwrap_or(0) as usize;
        let p = m.get::<usize>(r + VARIANTS).unwrap_or(0);
        if n <= 256 {
            for i in 0..n {
                match m.get::<u32>(p + i * VARIANT_SIZE) {
                    Some(v) if v != 0 && !list.contains(&v) => list.push(v),
                    Some(_) => {}
                    None => break,
                }
            }
        }
        let props = m.get::<usize>(r + PROPS).unwrap_or(0);
        let np = m.get::<u16>(r + PROP_COUNT).unwrap_or(0) as usize;
        if default.is_none() && np <= 64 {
            for i in 0..np {
                let q = props + i * 24;
                if m.get::<u32>(q) == Some(PROP_DEFAULT) && m.get::<u32>(q + 12).unwrap_or(0) != 0 {
                    default = m.get::<usize>(q + 16).and_then(|v| m.get::<u32>(v));
                }
            }
        }
        at = m.get::<u32>(r + PARENT).filter(|h| *h != 0).and_then(|h| pieces.get(&h).copied());
    }
    if all.is_empty() {
        all = foreign;
    }
    let first = default
        .filter(|d| all.contains(d))
        .or_else(|| all.contains(&USUAL_VARIANT).then_some(USUAL_VARIANT));
    if let Some(i) = first.and_then(|f| all.iter().position(|v| *v == f)) {
        let v = all.remove(i);
        all.insert(0, v);
    }
    all
}

/// Whether the game's code at `rva` starts with `want`.
pub fn code_is(rva: u32, want: &[u8; 16]) -> bool {
    Mem::default().get::<[u8; 16]>(game_addr(rva)) == Some(*want)
}

/// A model's clothing sets, from the game's list at `at`: hash, and whether the game uses it.
pub fn set_list(at: usize) -> Vec<(u32, bool)> {
    const SIZE: usize = 0x20;
    const USED: usize = 0x18;
    let mut m = Mem::default();
    let n = m.get::<u32>(at + 4).unwrap_or(0) as usize;
    let p = m.get::<usize>(at + 8).unwrap_or(0);
    if at == 0 || n > 4096 {
        return Vec::new();
    }
    (0..n)
        .map_while(|i| Some((m.get::<u32>(p + i * SIZE)?, m.get::<u8>(p + i * SIZE + USED)? != 0)))
        .collect()
}

/// The listed pieces not in `skip`: hash, kind, and whether it is part of the body.
pub fn brief(skip: &BTreeSet<u32>) -> Option<Vec<(u32, u32, bool)>> {
    let mut m = Mem::default();
    for (rva, want) in SITES {
        if m.get::<[u8; 7]>(game_addr(rva)) != Some(want) {
            return None;
        }
    }
    let pieces = table(&mut m, PIECES, PIECE_SIZE)?;
    let kept = kinds(&mut m)?;
    Some(
        pieces
            .iter()
            .filter(|(h, _)| !skip.contains(h))
            .map(|(h, rec)| {
                let k = kind_of(&mut m, &pieces, *rec);
                (*h, k, kept.get(&k).copied().unwrap_or(false))
            })
            .collect(),
    )
}

/// The listed pieces not in `skip`, with their styles.
pub fn details(skip: &BTreeSet<u32>) -> Option<Vec<Raw>> {
    let mut m = Mem::default();
    let pieces = table(&mut m, PIECES, PIECE_SIZE)?;
    if pieces.keys().all(|h| skip.contains(h)) {
        return Some(Vec::new());
    }
    let kept = kinds(&mut m)?;
    Some(
        pieces
            .iter()
            .filter(|(h, _)| !skip.contains(h))
            .map(|(h, rec)| {
                let kind = kind_of(&mut m, &pieces, *rec);
                let variants = variants(&mut m, &pieces, *rec);
                let look = look(&mut m, &pieces, *rec);
                Raw { hash: *h, name: String::new(), variants, kind, body: kept.get(&kind).copied().unwrap_or(false), look }
            })
            .collect(),
    )
}

/// Whether the game lists all of these pieces now.
pub fn lists(hashes: &[u32]) -> bool {
    let mut m = Mem::default();
    table(&mut m, PIECES, PIECE_SIZE).is_some_and(|t| hashes.iter().all(|h| t.contains_key(h)))
}

/// How many pieces the game lists now: it adds and drops pieces as characters come and go.
pub fn count() -> Option<usize> {
    let mut m = Mem::default();
    if m.get::<[u8; 7]>(game_addr(SITES[0].0)) != Some(SITES[0].1) {
        return None;
    }
    let t: usize = m.get(game_addr(PIECES))?;
    let n = (m.get::<u32>(t + 0x18)? & 0x0FFF_FFFF) as usize;
    let groups: usize = m.get(t + 0x20)?;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return None;
    }
    let mut used = 0;
    for g in 0..n {
        used += m.get::<[u8; 16]>(groups + g * 0xD0)?.iter().filter(|c| **c < 0x80).count();
    }
    Some(used)
}

/// Reads everything. `Err` says why it can't be read (yet).
pub fn read() -> Result<Found, &'static str> {
    let mut m = Mem::default();
    for (rva, want) in SITES {
        if m.get::<[u8; 7]>(game_addr(rva)) != Some(want) {
            return Err("this version is not supported");
        }
    }
    let pieces = table(&mut m, PIECES, PIECE_SIZE).ok_or("the clothing list is not loaded yet")?;
    let outfits = table(&mut m, OUTFITS, OUTFIT_SIZE).ok_or("the outfit list is not loaded yet")?;

    let kept = kinds(&mut m).ok_or("the clothing kinds are not loaded yet")?;
    let with_variants: Vec<(u32, Vec<u32>, u32)> = pieces
        .iter()
        .map(|(h, r)| (*h, variants(&mut m, &pieces, *r), kind_of(&mut m, &pieces, *r)))
        .collect();
    // Every hash a name is wanted for.
    let mut wanted: BTreeMap<u32, Option<String>> = BTreeMap::new();
    wanted.extend(kept.keys().map(|k| (*k, None)));
    for (h, v, _) in &with_variants {
        wanted.insert(*h, None);
        wanted.extend(v.iter().map(|v| (*v, None)));
    }
    wanted.extend(outfits.keys().map(|h| (*h, None)));

    let dict: usize = m.get(game_addr(NAMES)).ok_or("the names are not loaded yet")?;
    let n = (m.get::<u32>(dict + 0x10).unwrap_or(0) & 0x0FFF_FFFF) as usize;
    let groups: usize = m.get(dict + 0x18).unwrap_or(0);
    if !n.is_power_of_two() || n > 0x10_0000 {
        return Err("the names are not loaded yet");
    }
    for g in 0..n {
        let base = groups + g * 0x110;
        let ctrl: [u8; 16] = m.get(base).ok_or("the names can't be read")?;
        for (i, c) in ctrl.iter().enumerate() {
            if *c >= 0x80 {
                continue;
            }
            let slot = base + 0x10 + 16 * i;
            let Some(hash) = m.get::<u32>(slot) else { continue };
            let Some(w) = wanted.get_mut(&hash).filter(|w| w.is_none()) else { continue };
            let Some(p) = m.get::<usize>(slot + 8) else { continue };
            *w = m.text(p).filter(|s| name_hash(s) == hash);
        }
    }
    let name = |h: u32| wanted.get(&h).cloned().flatten();

    let kind_names = kept.keys().filter_map(|k| Some((*k, name(*k)?))).collect();
    let mut found = Found {
 kind_names, pieces: Vec::new(), outfits: Vec::new(), variant_names: BTreeMap::new(), unnamed: Vec::new() };
    for (hash, variants, kind) in with_variants {
        let body = kept.get(&kind).copied().unwrap_or(false);
        for v in &variants {
            if let Some(s) = name(*v) {
                found.variant_names.insert(*v, s);
            }
        }
        match name(hash) {
            Some(n) if !n.contains("PARACHUTE") && !n.starts_with("GARMENT_PHONE") => {
                // No variant: nothing to wear (a shared base entry).
                if !variants.is_empty() {
                    found.pieces.push(Raw { hash, name: n, variants, kind, body, look: Vec::new() });
                }
            }
            Some(_) => {}
            None if variants.is_empty() => {}
            None => {
                let look = pieces.get(&hash).map(|r| look(&mut m, &pieces, *r)).unwrap_or_default();
                found.unnamed.push(Raw { hash, name: String::new(), variants, kind, body, look });
            }
        }
    }
    for (hash, rec) in outfits {
        let n = name(hash).unwrap_or_default();
        let count = m.get::<u32>(rec + OUTFIT_COUNT).unwrap_or(0) as usize;
        let p = m.get::<usize>(rec + OUTFIT_ITEMS).unwrap_or(0);
        if (1..=64).contains(&count) {
            let items: Vec<(u32, u32)> =
                (0..count).filter_map(|i| m.get::<[u32; 2]>(p + 8 * i)).map(|[h, v]| (h, v)).collect();
            if items.len() == count {
                found.outfits.push(RawOutfit { hash, name: n, items });
            }
        }
    }
    Ok(found)
}

/// One piece's record, without reading the whole list.
fn record(m: &mut Mem, hash: u32) -> Option<usize> {
    let t: usize = m.get(game_addr(PIECES))?;
    if m.get::<u8>(t + 0x28)? != 1 {
        return None;
    }
    let records: usize = m.get(t + 0x10)?;
    let n = (m.get::<u32>(t + 0x18)? & 0x0FFF_FFFF) as usize;
    let groups: usize = m.get(t + 0x20)?;
    if !n.is_power_of_two() || n > 0x1_0000 {
        return None;
    }
    for g in 0..n {
        let base = groups + g * 0xD0;
        let ctrl: [u8; 16] = m.get(base)?;
        let keys: [[u8; 12]; 16] = m.get(base + 0x10)?;
        for (c, k) in ctrl.iter().zip(&keys) {
            if *c < 0x80 && k[..4] == hash.to_le_bytes() {
                let index = u32::from_le_bytes([k[4], k[5], k[6], k[7]]) as usize;
                let rec = records + index * PIECE_SIZE;
                return (index < n * 16 && m.get::<u32>(rec)? == hash).then_some(rec);
            }
        }
    }
    None
}

/// Test: where the style record that holds a piece's model id is (its own, or its parent's).
pub fn style_record(hash: u32, variant: u32) -> Option<usize> {
    let mut m = Mem::default();
    if !SITES.iter().all(|(rva, want)| m.get::<[u8; 7]>(game_addr(*rva)) == Some(*want)) {
        return None;
    }
    let mut at = hash;
    for _ in 0..8 {
        let rec = record(&mut m, at)?;
        let n = m.get::<i32>(rec + VARIANT_COUNT)?.clamp(0, 256) as usize;
        let list: usize = m.get(rec + VARIANTS)?;
        for k in 0..n {
            let v = list + k * VARIANT_SIZE;
            if m.get::<u64>(v + VARIANT_MODEL)? != 0 && m.get::<u32>(v)? == variant {
                return Some(v);
            }
        }
        at = m.get::<u32>(rec + PARENT)?;
        if at == 0 {
            break;
        }
    }
    None
}

/// The id of a piece's model in this style: its own, or the one it inherits.
pub fn model_of(hash: u32, variant: u32) -> Option<u64> {
    let mut m = Mem::default();
    if !SITES.iter().all(|(rva, want)| m.get::<[u8; 7]>(game_addr(*rva)) == Some(*want)) {
        return None;
    }
    let mut at = hash;
    let mut any = None;
    for _ in 0..8 {
        let rec = record(&mut m, at)?;
        let n = m.get::<i32>(rec + VARIANT_COUNT)?.clamp(0, 256) as usize;
        let list: usize = m.get(rec + VARIANTS)?;
        for k in 0..n {
            let v = list + k * VARIANT_SIZE;
            let id = m.get::<u64>(v + VARIANT_MODEL)?;
            if id != 0 && m.get::<u32>(v)? == variant {
                return Some(id);
            }
            // A piece may name a style only its parent's default has.
            if id != 0 && any.is_none() {
                any = Some(id);
            }
        }
        at = m.get::<u32>(rec + PARENT)?;
        if at == 0 {
            break;
        }
    }
    any
}

/// What a piece hides: for each layer of the body, where its 256 bits are. Bit n - 1 is part n.
pub fn hides(hash: u32, variant: u32) -> Vec<(u32, usize)> {
    let mut m = Mem::default();
    let mut out: Vec<(u32, usize)> = Vec::new();
    if !SITES.iter().all(|(rva, want)| m.get::<[u8; 7]>(game_addr(*rva)) == Some(*want)) {
        return out;
    }
    let mut at = hash;
    for _ in 0..8 {
        let Some(rec) = record(&mut m, at) else { break };
        let n = m.get::<i32>(rec + VARIANT_COUNT).unwrap_or(0).clamp(0, 256) as usize;
        let list: usize = m.get(rec + VARIANTS).unwrap_or(0);
        for k in 0..n {
            let v = list + k * VARIANT_SIZE;
            if m.get::<u32>(v) != Some(variant) {
                continue;
            }
            let (Some(masks), Some(count)) = (m.get::<usize>(v + HIDES), m.get::<u16>(v + HIDE_COUNT)) else { continue };
            for i in 0..usize::from(count.min(64)) {
                let one = masks + i * HIDE_SIZE;
                // The nearest record says it: what comes later is inherited.
                if let Some(layer) = m.get::<u32>(one).filter(|l| m.ok(one, HIDE_SIZE) && !out.iter().any(|o| o.0 == *l)) {
                    out.push((layer, one + 4));
                }
            }
        }
        at = m.get::<u32>(rec + PARENT).unwrap_or(0);
        if at == 0 {
            break;
        }
    }
    out
}
