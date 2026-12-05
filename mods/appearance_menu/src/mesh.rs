//! Puts a custom model's shape into a loaded piece, and the piece's own shape back.
//!
//! A loaded model keeps its file's layout in memory, its name in it. The new vertices and triangles
//! are written over the old; the copy on the graphics card follows by itself. The game loads models
//! again when it likes, so the copies are looked for and looked after while the piece is worn.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::appearance::Outfit;
use viper::{Flow, Game, ScriptHandle};
use viper_rt::engine::{self, rd};
use viper_rt::layout::game::{tex_request, txd_store};
use viper_rt::sys;

use crate::{catalog, fast, geo};

/// Texture parameters, by the hashes of their names: color, bumps, and two for shine.
const COLOR: u32 = 0xC8E8_C282;
const BUMPS: u32 = 0x1E77_BF4C;
const SHINE: u32 = 0xC6F4_6E79;
/// Not a parameter of the material: the palette of the row.
const PALETTE: u32 = 1;
const MAPS: [u32; 3] = [COLOR, BUMPS, SHINE];
/// Two more, to tell whose a row is.
const DETAIL: u32 = 0x7C00_55B9;
const SHINE_2: u32 = 0x739E_3D0D;
/// The picture the palette index is read from (place 4 of the character's shader copies).
const INDEX_PICTURE: u32 = 0xCDB6_A6B5;

/// What a person wears, one row for each thing: from the entity to its drawable, and from there to
/// the rows (the game keeps two lists).
const DRAWABLE: usize = 0x28;
const ROWS: [usize; 2] = [0x300, 0x5C0];
const ROW_FIRST: usize = 0x68;
const ROW_SIZE: usize = 0x80;
const ROW_MOST: usize = 64;
/// In a row: the picture for color, the palette it is tinted with, bumps, and two more.
const ROW_COLOR: usize = 0x18;
const ROW_TINT: usize = 0x20;
const ROW_BUMPS: usize = 0x28;
const ROW_DETAIL: usize = 0x30;
const ROW_SHINE_2: usize = 0x38;
const ROW_MS: u64 = 150;
const STREAMED: u64 = 1 << 63;

/// The models of pieces: id (`u64`), length (`u8`) and name, in the order of the ids.
static MODELS: &[u8] = include_bytes!("models.bin");

const ENDING: &[u8] = b".#dr\0";
const LOW: usize = 0x1_0000_0000;
const HIGH: usize = 0x7_0000_0000;
const TICK_MS: u64 = 30;
/// How far into a loaded copy of a model its name is looked for.
const COPY_LOOK: usize = 0x2000;
/// Names found outside a model's copy, to say a few of them.
static SKIPS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Bytes looked at on one tick: at first, and later.
const FAST: usize = 24 << 20;
const SLOW: usize = 3 << 20;
const REGIONS: usize = 1500;
/// Readability is asked anew for each part of a region.
const PART: usize = 1 << 20;
const CHECK_MS: u64 = 400;
const AGAIN_MS: u64 = 2_500;
const AGAIN_MOST: u32 = 4;
const STREAM_MS: u64 = 10_000;
const OFF_MS: u64 = 700;
const FREE_MS: u64 = 3_000;
const WORN_MS: u64 = 1_000;
/// How long a piece may take to be worn.
const GRACE_MS: u64 = 25_000;
/// The most memory a model's records take.
const RECORDS: usize = 0x40000;
/// The link inside a texture.
const LINK: usize = 0x50;
/// Where a link keeps the address of its texture's view.
const LINK_VIEW: usize = 0x18;
/// A view, as the GPU reads it: a tag and the words that name the texture.
const VIEW: usize = 32;
const VIEW_TAG: &[u8] = b"vVIE";
/// The game's list of streamed textures: a texture's number is in the bytes 6 and 7 of what its
/// handle points to, and its place in the list holds the texture.
const STREAMED_LIST: u32 = 0x09C3_E108;
const STREAMED_ENTRY: usize = 16;
const STREAMED_MOST: usize = 1 << 16;
const PAGE: usize = 0x1000;
const FILE_POINTER: u64 = 0x5000_0000;
/// Vertex and index buffer records: element size and kind, then flags.
const VERTEX: (u32, u32) = (0x0009_0004, 0x1601);
const INDEX: (u32, u32) = (0x0008_0004, 0x1380);
const MOST_BYTES: usize = 8 << 20;

struct Data {
    record: usize,
    at: usize,
    old: Vec<u8>,
    new: Vec<u8>,
}

/// One copy of a model in memory, or one of its parts.
struct Spot {
    name_at: usize,
    vertices: Data,
    index: Data,
    /// The counts of the triangles: where, before and after.
    counts_at: usize,
    counts: ([u8; 8], [u8; 8]),
}

/// A picture of the mod's own, and the texture it replaces.
struct Image {
    param: u32,
    id: i32,
    /// The texture object, once the game has made it.
    object: usize,
}

/// Changed bytes of a model's material: a link to a texture, or numbers.
struct Link {
    name_at: usize,
    at: usize,
    old: Vec<u8>,
    new: Vec<u8>,
}

impl Link {
    /// Whether the bytes are still the changed ones. The model was checked to be there.
    fn holds(&self) -> bool {
        readable(self.at, self.new.len()) && bytes(self.at, self.new.len()) == &self.new[..]
    }
}

/// What a piece hides, changed.
struct Hidden {
    at: usize,
    old: [u8; 32],
    new: [u8; 32],
}

/// A changed place in a row.
/// A view of the game's texture that shows the custom picture instead, as the GPU reads it.
struct Swap {
    /// The game's texture and its view.
    texture: usize,
    at: usize,
    /// What the game had there.
    old: [u8; VIEW],
}

struct Cell {
    at: usize,
    old: u64,
    new: u64,
}

struct Active {
    /// Only this copy of the model is changed.
    copy: Option<crate::copy::Copy>,
    copy_said: bool,
    /// The game's own textures of the model, to find its row by.
    marks: Vec<(u32, u64)>,
    cells: Vec<Cell>,
    swaps: Vec<Swap>,
    rows_said: bool,
    /// What its files held, to see whether it is the same model again.
    key: u64,
    images: Vec<Image>,
    links: Vec<Link>,
    numbers: Vec<(u32, Vec<f32>)>,
    hide: Vec<(u32, [u32; 8])>,
    hidden: Vec<Hidden>,
    told: bool,
    /// A link was changed since the piece was last put on.
    fresh: bool,
    /// When to put the piece on again: a character has their own copy of the links, made then.
    again: Option<u64>,
    /// How often that was done.
    times: u32,
    label: String,
    piece: u32,
    variant: u32,
    who: ScriptHandle,
    until: u64,
    /// The new shape, if there is one, and the copies of the model found so far.
    mesh: Option<geo::Mesh>,
    copies: Vec<usize>,
    name: Option<String>,
    spots: Vec<Spot>,
}

#[derive(Default)]
pub struct State {
    /// Pictures made so far, by what they are: the game keeps them.
    made: Vec<(u64, i32)>,
    /// Their files, which the game reads while it makes them.
    files: Vec<Vec<u8>>,
    active: Vec<Active>,
    running: bool,
    at: usize,
    first: bool,
    checked: u64,
    rowed: u64,
    worn: u64,
}

pub type Shared = Rc<RefCell<State>>;

/// The name of the model with this id.
pub fn name_of(id: u64) -> Option<&'static str> {
    let mut i = 0;
    while let Some(b) = MODELS.get(i..i + 9) {
        let n = (b[8] & 0x7F) as usize;
        if b[..8] == id.to_le_bytes() {
            return core::str::from_utf8(MODELS.get(i + 9..i + 9 + n)?).ok();
        }
        i += 9 + n;
    }
    None
}

/// Whether the model with this id has a picture of its own, which can be replaced.
pub fn has_picture(id: u64) -> bool {
    let mut i = 0;
    while let Some(b) = MODELS.get(i..i + 9) {
        if b[..8] == id.to_le_bytes() {
            return b[8] & 0x80 != 0;
        }
        i += 9 + (b[8] & 0x7F) as usize;
    }
    false
}

fn readable(at: usize, len: usize) -> bool {
    let mut p = at;
    while p < at + len {
        match sys::query(p) {
            Some(r) if r.readable() && r.base + r.size > p => p = r.base + r.size,
            _ => return false,
        }
    }
    true
}

fn bytes(at: usize, len: usize) -> &'static [u8] {
    // SAFETY: every caller has just checked that the range is readable, and is done with it on
    // this tick.
    unsafe { core::slice::from_raw_parts(at as *const u8, len) }
}

/// The first write to memory the graphics card has a copy of is noticed, and the copy made again.
fn write(at: usize, b: &[u8]) {
    // SAFETY: inside a buffer that was checked on this tick; a plain write, as the game's own.
    unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), at as *mut u8, b.len()) }
}

fn named(at: usize, name: &str) -> bool {
    let n = name.len();
    readable(at, n + ENDING.len()) && bytes(at, n) == name.as_bytes() && bytes(at + n, ENDING.len()) == ENDING
}

/// A buffer's data, if its record is of this kind.
fn data(record: usize, kind: (u32, u32)) -> Option<(usize, usize)> {
    if !readable(record, 0x50) {
        return None;
    }
    // SAFETY: just checked to be readable.
    let (words, k, flags, at) = unsafe { (rd::<u32>(record + 8), rd::<u32>(record + 12), rd::<u32>(record + 16), rd::<usize>(record + 24)) };
    let len = words as usize * 4;
    ((k, flags) == kind && len >= geo::LEAST && len < MOST_BYTES && (LOW..HIGH).contains(&at) && at % 4 == 0 && readable(at, len))
        .then_some((at, len))
}

struct Part {
    vertices: (usize, usize, usize),
    index: (usize, usize, usize),
    counts_at: usize,
    pos: Vec<[f32; 3]>,
    /// Where the list that names this part does so: parts of one shape are named one after the other.
    listed: usize,
}

/// The records of the model whose name is at `name_at`: where they begin, and their length. They
/// begin on a page, and say so themselves: at +8 is a pointer to where begin and length are.
fn records(name_at: usize) -> Option<(usize, usize)> {
    let mut page = name_at & !(PAGE - 1);
    let last = name_at.saturating_sub(RECORDS);
    while page > last && readable(page, PAGE) {
        // SAFETY: the page was just checked to be readable.
        let map = unsafe { rd::<usize>(page + 8) };
        if map > page && map < page + RECORDS && map % 8 == 0 && readable(map, 24) {
            // SAFETY: as above.
            let word = unsafe { rd::<u64>(map + 16) };
            let len = (word >> 48) as usize * 16;
            if word & 0xFFFF_FFFF_FFFF == page as u64 {
                return (name_at < page + len && readable(page, len)).then_some((page, len & !7));
            }
        }
        page -= PAGE;
    }
    None
}

/// The parts of the model whose name is at `name_at`.
fn parts(name_at: usize) -> Vec<Part> {
    let Some((from, len)) = records(name_at) else { return Vec::new() };
    let words: Vec<usize> = bytes(from, len).chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default()) as usize).collect();
    let mut out: Vec<Part> = Vec::new();
    for k in 0..words.len() {
        let record = from + 8 * k;
        if record + 0x50 > from + len {
            break;
        }
        // SAFETY: inside the range that was checked.
        if unsafe { (rd::<u32>(record + 12), rd::<u32>(record + 16)) } != VERTEX {
            continue;
        }
        let Some((at, len)) = data(record, VERTEX) else { continue };
        for (i, _) in words.iter().enumerate().filter(|w| *w.1 == record) {
            let geometry = (from + 8 * i).wrapping_sub(8);
            if !readable(geometry, 0x48) {
                continue;
            }
            // SAFETY: just checked to be readable.
            let counts = unsafe { rd::<usize>(geometry + 0x40) };
            if !(LOW..HIGH).contains(&counts) || !readable(counts, 16) {
                continue;
            }
            // SAFETY: as above.
            let index = unsafe { rd::<usize>(counts) };
            if !(LOW..HIGH).contains(&index) {
                continue;
            }
            let Some((iat, ilen)) = data(index, INDEX) else { continue };
            let Some((pos, tri)) = geo::read(bytes(at, len), bytes(iat, ilen)) else { continue };
            if tri.iter().flatten().any(|v| *v as usize >= pos.len()) || pos.is_empty() {
                continue;
            }
            let listed = words.iter().position(|w| *w == geometry).map_or(0, |i| from + 8 * i);
            out.push(Part { vertices: (record, at, len), index: (index, iat, ilen), counts_at: counts + 8, pos, listed });
            break;
        }
    }
    out
}

/// The parts that are one shape together: the same model near, and far away.
fn groups(mut parts: Vec<Part>) -> Vec<Vec<Part>> {
    parts.sort_by_key(|p| p.listed);
    let mut out: Vec<Vec<Part>> = Vec::new();
    for p in parts {
        match out.last_mut().filter(|g| g.last().is_some_and(|l| l.listed != 0 && l.listed + 8 == p.listed)) {
            Some(g) => g.push(p),
            None => out.push(alloc::vec![p]),
        }
    }
    out
}

/// Index data whose triangles are all nothing.
fn nothing(ib: &[u8]) -> Vec<u8> {
    let mut out = ib.to_vec();
    let word = |i: usize| ib.get(i..i + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap_or_default()));
    let (m, t) = ((word(0) & 0xFFFF) as usize, word(4) as usize);
    for k in 0..t {
        let at = 4 * (3 + 4 * m + k);
        if at + 4 <= out.len() {
            let w = word(at) & 0xFFE0_0000;
            out[at..at + 4].copy_from_slice(&w.to_le_bytes());
        }
    }
    out
}

impl Active {
    /// Changes the copy whose name is at `name_at`.
    fn change(&mut self, name_at: usize) {
        if self.copies.contains(&name_at) {
            return;
        }
        self.copies.push(name_at);
        let groups = match &self.mesh {
            Some(_) => groups(parts(name_at)),
            None => Vec::new(),
        };
        if groups.is_empty() && self.mesh.is_some() {
            viper::log!("mesh: nothing to change at {name_at:X}");
        }
        for group in &groups {
            let places: Vec<Vec<[f32; 3]>> = group.iter().map(|p| p.pos.clone()).collect();
            let Some(mesh) = &self.mesh else { break };
            let shapes = geo::split(mesh, &places);
            let (mut used, mut lost) = (0, 0);
            for (p, shape) in group.iter().zip(&shapes) {
                let (vb, ib) = (bytes(p.vertices.1, p.vertices.2).to_vec(), bytes(p.index.1, p.index.2).to_vec());
                let mut old = [0u8; 8];
                old.copy_from_slice(bytes(p.counts_at, 8));
                let mut counts = old;
                let built = if shape.triangles.is_empty() { None } else { geo::build(&vb, &ib, shape) };
                let (new_vb, new_ib) = match built {
                    Some(b) => {
                        counts[..2].copy_from_slice(&(b.counts[0] as u16).to_le_bytes());
                        counts[2..4].copy_from_slice(&(b.counts[1] as u16).to_le_bytes());
                        counts[4..8].copy_from_slice(&(b.counts[2] << 8).to_le_bytes());
                        used += b.counts[1] as usize;
                        lost += shape.triangles.len().saturating_sub(b.counts[1] as usize);
                        (b.vertices, b.index)
                    }
                    None => {
                        lost += shape.triangles.len();
                        (vb.clone(), nothing(&ib))
                    }
                };
                let spot = Spot {
                    name_at,
                    vertices: Data { record: p.vertices.0, at: p.vertices.1, old: vb, new: new_vb },
                    index: Data { record: p.index.0, at: p.index.1, old: ib, new: new_ib },
                    counts_at: p.counts_at,
                    counts: (old, counts),
                };
                spot.put(true);
                viper::log!("mesh:   vertices {:X} (record {:X}), triangles {:X}, at {name_at:X}", p.vertices.1, p.vertices.0, p.index.1);
                self.spots.push(spot);
            }
            let room: usize = places.iter().map(Vec::len).sum();
            viper::log!("mesh: {} parts with room for {room} vertices: {used} triangles, {lost} left out", group.len());
        }
        self.pictures(name_at);
    }

    /// Makes the model at `name_at` use the custom pictures.
    fn pictures(&mut self, name_at: usize) {
        let nothing = self.images.iter().all(|i| i.object == 0) && self.numbers.is_empty();
        if nothing || self.links.iter().any(|l| l.name_at == name_at) {
            return;
        }
        // All pictures at once: the piece is put on again after that.
        if self.images.iter().any(|i| i.object == 0) {
            return;
        }
        for (at, param) in textures(name_at, &[BUMPS, DETAIL, SHINE_2]) {
            // SAFETY: `textures` has just checked the place.
            let mark = (param, unsafe { rd::<u64>(at) });
            if mark.1 & STREAMED != 0 && !self.marks.contains(&mark) {
                self.marks.push(mark);
            }
        }
        let mut found = false;
        for (at, param) in textures(name_at, &MAPS) {
            let Some(image) = self.images.iter().find(|i| i.param == param) else { continue };
            found |= param == COLOR;
            // SAFETY: `textures` has just checked the place.
            let old = unsafe { rd::<u64>(at) };
            // A copy gets handles of its own, shaped as the game's.
            let own = self.copy.and_then(|_| own_handle(old, image.object - LINK));
            let new = own.unwrap_or(image.object as u64).to_le_bytes().to_vec();
            self.links.push(Link { name_at, at, old: bytes(at, 8).to_vec(), new });
        }
        // Test: what a copy's material holds in its picture places.
        if self.copy.is_some() {
            for (shader, param, word) in parameters(name_at) {
                if word & 3 != 0 {
                    continue;
                }
                // SAFETY: `parameters` has just checked the shader.
                let table = unsafe { rd::<usize>(shader + 0x10) };
                let at = table.wrapping_add(2 * word as usize);
                if !readable(at, 8) {
                    continue;
                }
                // SAFETY: checked right before.
                let v = unsafe { rd::<u64>(at) };
                let p = (v & !STREAMED) as usize;
                let inside: Vec<u64> = if readable(p, 0x60) { (0..12).map(|k| unsafe { rd::<u64>(p + 8 * k) }).collect() } else { Vec::new() };
                viper::log!("copy: material {param:08X} at {at:X} = {v:X}: {inside:X?}");
            }
        }
        // Test: the copy names its bumps texture where it named its picture, to see whether the
        // game finds textures by name when it dresses someone.
        if let Some(c) = self.copy.filter(|_| NAME_SWAP_TEST) {
            let name_of_texture = |param: u32| {
                textures(name_at, &[param]).first().and_then(|&(at, _)| {
                    // SAFETY: `textures` has just checked the place.
                    let t = streamed_texture(unsafe { rd::<u64>(at) })?;
                    let n = (readable(t + 0x30, 8)).then(|| unsafe { rd::<usize>(t + 0x30) })?;
                    (readable(n + 8, 8)).then(|| unsafe { rd::<u64>(n + 8) })
                })
            };
            if let (Some(from), Some(to)) = (name_of_texture(INDEX_PICTURE), name_of_texture(BUMPS)) {
                let mut swapped = 0;
                for object in c.objects() {
                    let mut p = object;
                    while p + 8 <= object + COPY_LOOK * 4 && readable(p, 8) {
                        // SAFETY: checked right before.
                        if unsafe { rd::<u64>(p) } == from {
                            write(p, &to.to_le_bytes());
                            swapped += 1;
                        }
                        p += 8;
                    }
                }
                viper::log!("copy: texture name {from:016X} -> {to:016X} in {swapped} places");
            }
        }
        // A copy's own material: the picture the palette index is read from is ours too.
        if self.copy.is_some() {
            if let Some(image) = self.images.iter().find(|i| i.param == COLOR) {
                // Test: the bumps texture's handle (a real one of the game) in the picture's place.
                let bumps = textures(name_at, &[BUMPS]).first().map(|&(at, _)| unsafe { rd::<u64>(at) });
                for (at, _) in textures(name_at, &[INDEX_PICTURE]) {
                    // SAFETY: `textures` has just checked the place.
                    let old = unsafe { rd::<u64>(at) };
                    let own = if HANDLE_SWAP_TEST { bumps } else { own_handle(old, image.object - LINK) };
                    if HANDLE_SWAP_TEST {
                        viper::log!("copy: test: picture handle {old:X} -> {:X?}", own);
                    }
                    let new = own.unwrap_or(image.object as u64).to_le_bytes().to_vec();
                    if !self.links.iter().any(|l| l.at == at) {
                        self.links.push(Link { name_at, at, old: bytes(at, 8).to_vec(), new });
                    }
                }
            }
        }
        for (at, param, room) in numbers(name_at) {
            let Some((_, v)) = self.numbers.iter().find(|n| n.0 == param) else { continue };
            let new: Vec<u8> = v.iter().take(room).flat_map(|x| x.to_le_bytes()).collect();
            if !self.links.iter().any(|l| l.at == at) {
                self.links.push(Link { name_at, at, old: bytes(at, new.len()).to_vec(), new });
            }
        }
        let mut changed = 0;
        for l in self.links.iter().filter(|l| l.name_at == name_at) {
            write(l.at, &l.new);
            changed += 1;
        }
        if changed > 0 {
            self.fresh = true;
            viper::log!("mesh: {changed} things of the material changed at {name_at:X}");
        }
        if !found && !self.images.is_empty() && !self.told {
            self.told = true;
            viper::log!("mesh: {}: this base has no picture of its own", self.label);
        }
    }

    /// Makes the piece hide the parts of the body the model says.
    fn hide(&mut self) {
        if self.hide.is_empty() || !self.hidden.is_empty() {
            return;
        }
        for (layer, at) in catalog::hides(self.piece, self.variant) {
            let Some((_, bits)) = self.hide.iter().find(|h| h.0 == layer) else { continue };
            let mut new = [0u8; 32];
            for (c, b) in new.chunks_exact_mut(4).zip(bits) {
                c.copy_from_slice(&b.to_le_bytes());
            }
            let mut old = [0u8; 32];
            old.copy_from_slice(bytes(at, 32));
            write(at, &new);
            self.hidden.push(Hidden { at, old, new });
        }
        if !self.hidden.is_empty() {
            self.fresh = true;
            viper::log!("mesh: {}: hides other parts of the body ({})", self.label, self.hidden.len());
        }
    }
}

/// The numbers of the model's material: where, the hash of the name, and how many.
fn numbers(name_at: usize) -> Vec<(usize, u32, usize)> {
    let mut out: Vec<(usize, u32, usize)> = Vec::new();
    for (shader, param, word) in parameters(name_at) {
        if word & 0xFF != 3 {
            continue;
        }
        let (offset, room) = ((word >> 8 & 0x3FFF) as usize, (word >> 22) as usize);
        // SAFETY: `parameters` has just checked the shader.
        let block = unsafe { rd::<usize>(shader + 8) };
        if !(LOW..HIGH).contains(&block) || !readable(block, 8) {
            continue;
        }
        // SAFETY: as above.
        let at = unsafe { rd::<usize>(block) }.wrapping_add(offset);
        if (1..=4).contains(&room) && (LOW..HIGH).contains(&at) && readable(at, 4 * room) && !out.iter().any(|o| o.0 == at) {
            out.push((at, param, room));
        }
    }
    out
}

/// Every parameter of the model's shaders: the shader, the hash of the name, and the word that says
/// where the value is.
fn parameters(name_at: usize) -> Vec<(usize, u32, u32)> {
    let Some((from, len)) = records(name_at) else { return Vec::new() };
    let words: Vec<u64> = bytes(from, len).chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or_default())).collect();
    let mut out = Vec::new();
    for (k, w) in words.iter().enumerate() {
        // A shader names its list of parameters at +0x20: a place in these records.
        let at = if (FILE_POINTER..FILE_POINTER + len as u64).contains(w) {
            (*w - FILE_POINTER) as usize
        } else if (from as u64..(from + len) as u64).contains(w) {
            (*w - from as u64) as usize
        } else {
            continue;
        };
        let Some(shader) = (from + 8 * k).checked_sub(0x20).filter(|s| *s >= from) else { continue };
        if at % 8 != 0 || at + 8 > len || shader + 0x28 > from + len {
            continue;
        }
        let head = bytes(from + at, 8);
        let (pictures, count) = (head[1] as usize, head[4] as usize);
        if pictures == 0 || pictures > 30 || count < pictures || count > 120 || at + 8 + 8 * count > len {
            continue;
        }
        let list = &words[at / 8 + 1..at / 8 + 1 + count];
        // The pictures come first, each with its own place.
        if list.iter().take(pictures).enumerate().any(|(i, w)| (*w >> 32) as usize != 4 * i) {
            continue;
        }
        out.extend(list.iter().map(|w| (shader, *w as u32, (*w >> 32) as u32)));
    }
    out
}

/// The texture places of the model whose name is at `name_at`, and what each is for.
fn textures(name_at: usize, which: &[u32]) -> Vec<(usize, u32)> {
    let mut out: Vec<(usize, u32)> = Vec::new();
    for (shader, param, word) in parameters(name_at) {
        if word & 3 != 0 || !which.contains(&param) {
            continue;
        }
        // SAFETY: `parameters` has just checked the shader.
        let table = unsafe { rd::<usize>(shader + 0x10) };
        let at = table.wrapping_add(2 * word as usize);
        if (LOW..HIGH).contains(&table) && table % 8 == 0 && readable(at, 8) && !out.contains(&(at, param)) {
            // SAFETY: as above.
            if unsafe { rd::<u64>(at) } != 0 {
                out.push((at, param));
            }
        }
    }
    out
}

impl Spot {
    /// Whether the model is still here, as it was found.
    fn there(&self, name: &str) -> bool {
        named(self.name_at, name)
            && data(self.vertices.record, VERTEX) == Some((self.vertices.at, self.vertices.old.len()))
            && data(self.index.record, INDEX) == Some((self.index.at, self.index.old.len()))
            && readable(self.counts_at, 8)
    }

    fn holds(&self, new: bool) -> bool {
        let pick = |d: &Data| {
            let b = if new { &d.new } else { &d.old };
            bytes(d.at, b.len()) == &b[..]
        };
        pick(&self.vertices) && pick(&self.index)
    }

    fn put(&self, new: bool) {
        let pick = |d: &Data| write(d.at, if new { &d.new } else { &d.old });
        pick(&self.vertices);
        pick(&self.index);
        write(self.counts_at, if new { &self.counts.1 } else { &self.counts.0 });
    }
}

/// The rows of a person, in both lists.
fn rows(ped: usize) -> Vec<usize> {
    let far = |p: usize| (0x1_0000..1 << 47).contains(&p) && p % 8 == 0;
    let mut out = Vec::new();
    if !readable(ped, DRAWABLE + 8) {
        return out;
    }
    // SAFETY: each place is checked to be readable right before.
    unsafe {
        let d = rd::<usize>(ped + DRAWABLE);
        if !far(d) || !readable(d, ROWS[1] + 8) {
            return out;
        }
        for list in ROWS {
            let first = rd::<usize>(d + list);
            if !far(first) {
                continue;
            }
            for k in 0..ROW_MOST {
                let row = first + ROW_FIRST + ROW_SIZE * k;
                // A row begins with eight bytes of ones; what comes after the last doesn't.
                if !readable(row, ROW_SIZE) || rd::<u64>(row) != u64::MAX || rd::<u64>(row + ROW_COLOR) == 0 {
                    break;
                }
                out.push(row);
            }
        }
    }
    out
}

/// Whether `p` can be an address of the game's.
fn pointer(p: usize) -> bool {
    (0x1_0000..1 << 47).contains(&p) && p % 8 == 0
}

/// The texture a streamed handle names, through the game's list.
fn streamed_texture(handle: u64) -> Option<usize> {
    if handle & STREAMED == 0 {
        return None;
    }
    let at = (handle & !STREAMED) as usize;
    let list_at = viper_rt::link::game_addr(STREAMED_LIST);
    if !readable(at, 8) || !readable(list_at, 8) {
        return None;
    }
    // SAFETY: both checked right before.
    let (number, list) = unsafe { (rd::<u16>(at + 6) as usize, rd::<usize>(list_at)) };
    let entry = list.checked_add(number * STREAMED_ENTRY)?;
    if number == 0 || number >= STREAMED_MOST || !pointer(list) || !readable(entry, 8) {
        return None;
    }
    // SAFETY: as above.
    let texture = unsafe { rd::<usize>(entry) };
    (pointer(texture) && readable(texture, LINK + LINK_VIEW + 8)).then_some(texture)
}

const OWN_HANDLES_OFF: bool = true;
/// Test (2026-12-06, changed nothing on screen): swap a copy's texture names after it loaded.
const NAME_SWAP_TEST: bool = false;
/// Test: a copy's picture place gets the game's own bumps handle, to see whether handles are read when someone is dressed.
const HANDLE_SWAP_TEST: bool = false;

/// Numbers of the streamed texture list taken for our pictures.
static TAKEN: [core::sync::atomic::AtomicUsize; 32] = [const { core::sync::atomic::AtomicUsize::new(0) }; 32];

/// A streamed handle of our own that names `texture`, shaped like `old` (a streamed handle of the
/// game's): a free entry of the game's texture list points at our texture, and an 8-byte block
/// like `old`'s names that entry.
fn own_handle(old: u64, texture: usize) -> Option<u64> {
    use core::sync::atomic::Ordering::Relaxed;
    // Off: the game reads entries of this list through its own page tables, and an entry that
    // points at our texture crashed it (2026-12-06).
    if OWN_HANDLES_OFF {
        return None;
    }
    if old & STREAMED == 0 {
        return None;
    }
    let block = (old & !STREAMED) as usize;
    let list_at = viper_rt::link::game_addr(STREAMED_LIST);
    if !readable(block, 8) || !readable(list_at, 8) {
        return None;
    }
    // SAFETY: checked right before.
    let (mut b, list) = unsafe { (rd::<[u8; 8]>(block), rd::<usize>(list_at)) };
    let number = u16::from_le_bytes([b[6], b[7]]) as usize;
    if !pointer(list) || !readable(list, STREAMED_MOST * STREAMED_ENTRY) {
        return None;
    }
    // SAFETY: the list was checked whole.
    let entry = |n: usize| unsafe { rd::<[u64; 2]>(list + n * STREAMED_ENTRY) };
    let theirs = entry(number);
    // The same texture again: the number taken for it before.
    let free = (1..STREAMED_MOST).rev().find(|&n| {
        let e = entry(n);
        e[0] == texture as u64 || (e == [0, 0] && !TAKEN.iter().any(|t| t.load(Relaxed) == n))
    })?;
    if entry(free)[0] != texture as u64 {
        if let Some(t) = TAKEN.iter().find(|t| t.load(Relaxed) == 0) {
            t.store(free, Relaxed);
        }
        write(list + free * STREAMED_ENTRY + 8, &theirs[1].to_le_bytes());
        write(list + free * STREAMED_ENTRY, &(texture as u64).to_le_bytes());
    }
    b[6..8].copy_from_slice(&(free as u16).to_le_bytes());
    let ours = alloc::boxed::Box::leak(alloc::boxed::Box::new(b)).as_ptr() as u64;
    viper::log!("mesh: texture number {free:X} for {texture:X} (instead of {number:X})");
    Some(STREAMED | ours)
}

/// The view a texture's link names, if it is one.
fn view_of(texture: usize) -> Option<usize> {
    // SAFETY: the caller checked the texture; the link and view are checked here.
    let view = unsafe { rd::<usize>(texture + LINK + LINK_VIEW) };
    (unsafe { rd::<usize>(texture + LINK + 8) } == texture && readable(view, VIEW) && bytes(view, 4) == VIEW_TAG)
        .then_some(view)
}

fn restore(a: &mut Active) {
    for s in a.swaps.drain(..) {
        // Only while the game's texture still has that view: else the place is another's now.
        if view_of(s.texture) == Some(s.at) {
            write(s.at, &s.old);
        }
    }
    for c in a.cells.drain(..) {
        // SAFETY: checked right before.
        if readable(c.at, 8) && unsafe { rd::<u64>(c.at) } == c.new {
            write(c.at, &c.old.to_le_bytes());
        }
    }
    for h in a.hidden.drain(..) {
        if readable(h.at, 32) && bytes(h.at, 32) == h.new {
            write(h.at, &h.old);
        }
    }
    let Some(name) = a.name.clone() else { return };
    for l in a.links.drain(..) {
        if named(l.name_at, &name) && l.holds() {
            write(l.at, &l.old);
        }
    }
    for s in a.spots.drain(..) {
        if s.there(&name) && s.holds(true) {
            s.put(false);
        }
    }
}

impl State {
    /// Whether anything is still worn, and by whom.
    fn check_worn(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        self.active.retain_mut(|a| {
            if now < a.until {
                return true;
            }
            let worn = g.ped_from_handle(a.who).and_then(|p| Outfit::of(g, &p).ok()).is_some_and(|o| {
                let on = o.items(g).iter().any(|i| i.hash == a.piece);
                o.release(g);
                on
            });
            if !worn {
                viper::log!("mesh: {} isn't worn any more", a.label);
                restore(a);
            }
            worn
        });
    }

    /// Puts the pictures into the rows of who wears the pieces.
    fn fill_rows(&mut self, g: &Game<'_>) {
        for a in &mut self.active {
            if a.marks.len() < 2 || a.images.is_empty() || a.images.iter().any(|i| i.object == 0) {
                continue;
            }
            let Some(ped) = g.ped_from_handle(a.who) else { continue };
            let rows = rows(ped.entity().address());
            // Rows that are gone: the list was made anew.
            a.cells.retain(|c| rows.iter().any(|r| (*r..*r + ROW_SIZE).contains(&c.at)));
            // What a row has that isn't tinted: the first one is the head's.
            // SAFETY: `rows` has just checked them.
            let plain = rows.first().map(|r| unsafe { rd::<u64>(*r + ROW_TINT) });
            for row in rows {
                // SAFETY: as above.
                let get = |at: usize| unsafe { rd::<u64>(row + at) };
                let was = |at: usize| a.cells.iter().find(|c| c.at == row + at && c.new == get(at)).map_or(get(at), |c| c.old);
                let same = [(BUMPS, ROW_BUMPS), (DETAIL, ROW_DETAIL), (SHINE_2, ROW_SHINE_2)]
                    .into_iter()
                    .filter(|(param, at)| a.marks.contains(&(*param, was(*at))))
                    .count();
                if same < 2 {
                    continue;
                }
                let mut want: Vec<(usize, u64)> = Vec::new();
                let texture = |param: u32| a.images.iter().find(|i| i.param == param).map(|i| (i.object - LINK) as u64);
                if let Some(t) = texture(COLOR) {
                    want.push((ROW_COLOR, t));
                    // The gray values of a picture pick colors from the row's palette. Without a
                    // palette of its own the picture's colors show as they are, untinted.
                    match texture(PALETTE) {
                        Some(p) => want.push((ROW_TINT, p)),
                        None => want.extend(plain.filter(|p| p & STREAMED == 0).map(|p| (ROW_TINT, p))),
                    }
                }
                if let Some(t) = texture(BUMPS) {
                    want.push((ROW_BUMPS, t));
                }
                for (at, new) in want {
                    let old = get(at);
                    if old == new {
                        continue;
                    }
                    a.cells.retain(|c| c.at != row + at);
                    a.cells.push(Cell { at: row + at, old, new });
                    write(row + at, &new.to_le_bytes());
                    if !a.rows_said {
                        a.rows_said = true;
                        viper::log!("mesh: {}: the picture is in the row at {row:X}", a.label);
                    }
                }
            }
        }
    }

    /// Makes the GPU read the custom picture where it reads the game's picture of the rows: the
    /// views of the game's textures that the rows had get a copy of the custom picture's view.
    /// The game writes a view again when more of its texture comes in, so this is kept up.
    /// A copy of a model is changed in the frame it has loaded, before it is drawn: the graphics
    /// card keeps what it saw first.
    fn fresh_copies(&mut self) {
        for a in self.active.iter_mut() {
            let (Some(c), Some(name)) = (a.copy, a.name.clone()) else { continue };
            // The pictures as soon as they are made, before anyone wears the copy.
            for i in a.images.iter_mut().filter(|i| i.object == 0) {
                i.object = object(i.id).unwrap_or(0);
            }
            for n in a.copies.clone() {
                if !a.links.iter().any(|l| l.name_at == n) {
                    a.pictures(n);
                }
            }
            let objects: Vec<usize> = c.objects().collect();
            for object in objects {
                if name.is_empty() || !readable(object, COPY_LOOK) {
                    continue;
                }
                let first = name.as_bytes()[0];
                for at in object..object + COPY_LOOK - name.len() {
                    // SAFETY: inside the range checked above.
                    if unsafe { rd::<u8>(at) } == first && named(at, &name) && !a.copies.contains(&at) {
                        viper::log!("mesh: {}: the copy is here at once ({at:X})", a.label);
                        a.change(at);
                    }
                }
            }
        }
    }

    fn keep_pictures(&mut self) {
        // A copy has its own material: the game's shared texture is left alone.
        for a in self.active.iter_mut().filter(|a| a.copy.is_none()) {
            let Some(ours) = a.images.iter().find(|i| i.param == COLOR && i.object != 0).map(|i| i.object - LINK) else {
                continue;
            };
            let Some(our_view) = (readable(ours, LINK + LINK_VIEW + 8)).then(|| view_of(ours)).flatten() else {
                continue;
            };
            let new: [u8; VIEW] = bytes(our_view, VIEW).try_into().unwrap_or([0; VIEW]);
            // Test: where the copy's texture handles live.
            if let Some(c) = a.copy.filter(|_| !a.copy_said && !a.cells.is_empty()) {
                a.copy_said = true;
                viper::log!("copy: {}: copy at {:X}, original at {:X}", a.label, c.object(), c.original_object());
                for cell in &a.cells {
                    let block = (cell.old & !STREAMED) as usize;
                    let number = if cell.old & STREAMED != 0 && readable(block, 8) {
                        // SAFETY: checked right before.
                        unsafe { rd::<u16>(block + 6) }
                    } else {
                        0
                    };
                    viper::log!(
                        "copy:   cell {:X} old {:X} new {:X}: block in copy {}, number {number:X}, texture {:X?}",
                        cell.at, cell.old, cell.new, c.holds(block), streamed_texture(cell.old)
                    );
                }
            }
            // The game's pictures the rows had, and their views now.
            let mut want: Vec<(usize, usize)> = Vec::new();
            for c in &a.cells {
                let Some(texture) = streamed_texture(c.old) else { continue };
                if c.new != ours as u64 || texture == ours {
                    continue;
                }
                if let Some(view) = view_of(texture) {
                    if view != our_view && !want.contains(&(texture, view)) {
                        want.push((texture, view));
                    }
                }
            }
            // Views that aren't the texture's any more are left alone.
            a.swaps.retain(|s| want.contains(&(s.texture, s.at)));
            for (texture, at) in want {
                if bytes(at, VIEW) == new {
                    continue;
                }
                let old: [u8; VIEW] = bytes(at, VIEW).try_into().unwrap_or([0; VIEW]);
                match a.swaps.iter_mut().find(|s| s.at == at) {
                    Some(s) => s.old = old,
                    None => {
                        viper::log!("mesh: {}: the picture shows through the game's texture at {texture:X}", a.label);
                        a.swaps.push(Swap { texture, at, old });
                    }
                }
                write(at, &new);
            }
        }
    }

    fn put_on_again(&mut self, g: &Game<'_>) {
        let now = g.now_ms();
        for a in &mut self.active {
            // A copy is changed before it is worn: putting it on again only risks losing it.
            if a.copy.is_some() {
                a.fresh = false;
                a.again = None;
                continue;
            }
            if core::mem::take(&mut a.fresh) {
                // Wait for the other copies of the model.
                a.again = Some(now + AGAIN_MS);
            }
            if a.again.is_some_and(|t| now >= t) {
                a.again = None;
                // Not worn for a moment is no reason to let go.
                a.until = a.until.max(now + STREAM_MS + FREE_MS);
                if a.times < AGAIN_MOST && put_on_again(g, a.who, a.piece).is_some() {
                    a.times += 1;
                }
            }
        }
    }

    fn check_spots(&mut self, now: u64) {
        for a in &mut self.active {
            a.hide();
            let Some(name) = a.name.clone() else { continue };
            let name = &name;
            // The pictures that have become ready.
            for i in a.images.iter_mut().filter(|i| i.object == 0) {
                i.object = object(i.id).unwrap_or(0);
            }
            // A model that was loaded again has its own material again.
            a.links.retain(|l| named(l.name_at, name) && l.holds());
            a.spots.retain(|s| {
                if !s.there(name) {
                    return false;
                }
                if !s.holds(true) {
                    if !s.holds(false) {
                        // Another model came to the same place.
                        return false;
                    }
                    s.put(true);
                }
                true
            });
            a.copies.retain(|c| named(*c, name));
            // A copy whose parts are gone is looked at anew.
            let gone = |c: &usize| a.mesh.is_some() && !a.spots.iter().any(|s| s.name_at == *c);
            let (lost, names): (Vec<usize>, Vec<usize>) = a.copies.iter().copied().partition(gone);
            if !lost.is_empty() && now % 8 == 0 {
                a.copies.retain(|c| !lost.contains(c));
            }
            for n in names {
                a.pictures(n);
            }
        }
    }

    fn find_names(&mut self) {
        for a in self.active.iter_mut().filter(|a| a.name.is_none()) {
            let Some(id) = a.copy.map(|c| c.original).or_else(|| catalog::model_of(a.piece, a.variant)) else { continue };
            match name_of(id) {
                // Never models of children.
                Some(n) if !n.contains("_mk") && !n.contains("_fk") => {
                    viper::log!("mesh: {} stands on {n}", a.label);
                    a.name = Some(n.to_string());
                }
                _ => {
                    viper::log!("mesh: {}: the model {id:016X} isn't known", a.label);
                    a.name = Some(String::new());
                }
            }
        }
    }

    /// Looks for the models' names in the next part of memory.
    fn look(&mut self) {
        let mut left = if self.first { FAST } else { SLOW };
        let mut regions = 0;
        let first: Vec<(u64, usize)> = self
            .active
            .iter()
            .enumerate()
            .filter_map(|(k, a)| {
                let n = a.name.as_ref()?.as_bytes().get(..8)?;
                Some((u64::from_le_bytes(n.try_into().ok()?), k))
            })
            .collect();
        if first.is_empty() {
            return;
        }
        while left > 0 && regions < REGIONS {
            if self.at >= HIGH {
                self.at = LOW;
                self.first = false;
                return;
            }
            regions += 1;
            let Some(r) = sys::query(self.at) else {
                self.at = HIGH;
                continue;
            };
            let end = r.base + r.size;
            if !r.readable() {
                self.at = end.max(self.at + 4096);
                continue;
            }
            let stop = end.min(self.at + PART);
            let mut found: Vec<(usize, usize)> = Vec::new();
            let mut p = (self.at + 3) & !3;
            while p + 8 <= stop {
                // SAFETY: the region was asked about right now.
                let v = unsafe { (p as *const u64).read_unaligned() };
                for &(f, k) in &first {
                    if v == f {
                        found.push((p, k));
                    }
                }
                p += 4;
            }
            left = left.saturating_sub(stop - self.at);
            self.at = stop.max(self.at + 16);
            for (p, k) in found {
                let a = &mut self.active[k];
                if a.name.as_deref().is_some_and(|n| named(p, n)) {
                    if let Some(c) = a.copy.filter(|c| !c.holds(p)) {
                        if SKIPS.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 40 {
                            viper::log!("mesh: {} skips {p:X} (copy at {:X}, original at {:X})", a.label, c.object(), c.original_object());
                        }
                        continue;
                    }
                    a.change(p);
                }
            }
        }
    }
}

/// The texture object of a picture, once the game has made it.
fn object(id: i32) -> Option<usize> {
    let (state, slot) = engine::texture_request_state(id)?;
    if state != tex_request::STATE_READY {
        return None;
    }
    let dict = engine::txd_dict(slot & txd_store::SLOT_MASK);
    if dict == 0 {
        return None;
    }
    // SAFETY: a loaded dictionary, which the request keeps loaded.
    let texture = unsafe { engine::txd_entries(dict) }.first().map(|e| e.1).filter(|t| *t != 0)?;
    // A model doesn't name the texture but the link inside it, which points back.
    let link = texture + LINK;
    // SAFETY: checked right before.
    (readable(link, 16) && unsafe { rd::<usize>(link + 8) } == texture).then_some(link)
}

fn key_of(b: &[u8]) -> u64 {
    b.iter().fold(0xCBF2_9CE4_8422_2325, |h, x| (h ^ u64::from(*x)).wrapping_mul(0x0100_0000_01B3))
}

/// The piece off for a moment, then on again.
fn put_on_again(g: &Game<'_>, who: ScriptHandle, piece: u32) -> Option<()> {
    let ped = g.ped_from_handle(who)?;
    let o = Outfit::of(g, &ped).ok()?;
    let items = o.items(g);
    o.release(g);
    if !items.iter().any(|i| i.hash == piece) {
        return None;
    }
    let rest: Vec<_> = items.iter().copied().filter(|i| i.hash != piece).collect();
    let with = fast::prepare(g, &items).ok()?.outfit;
    let without = match fast::prepare(g, &rest) {
        Ok(r) => r.outfit,
        Err(_) => {
            with.release(g);
            return None;
        }
    };
    // Both stay asked for until the end, so that the changed model isn't unloaded.
    g.when(STREAM_MS, move |_| fast::is_loaded(with) && fast::is_loaded(without), move |g, ok| {
        let ok = ok && g.ped_from_handle(who).is_some() && fast::apply(without, who);
        viper::log!("mesh: putting the piece on again: {ok}");
        g.after(OFF_MS, move |g| {
            if ok && g.ped_from_handle(who).is_some() {
                fast::apply(with, who);
            }
            g.after(FREE_MS, move |g| {
                with.release(g);
                without.release(g);
                Ok(())
            });
            Ok(())
        });
        Ok(())
    });
    Some(())
}

impl State {
    /// Has the game make a texture of a picture file, once.
    fn make(&mut self, file: Vec<u8>) -> Option<i32> {
        let key = key_of(&file);
        if let Some(m) = self.made.iter().find(|m| m.0 == key) {
            return Some(m.1);
        }
        let name = format!("apm_{key:016x}\0");
        // SAFETY: the file's buffer is kept, and doesn't move.
        let id = unsafe { engine::texture_request(&name[..name.len() - 1], file.as_ptr(), file.len() as u32) }?;
        self.made.push((key, id));
        self.files.push(file);
        Some(id)
    }
}

/// A picture of one color, as a DDS file.
fn plain(color: [u8; 4]) -> Vec<u8> {
    const SIDE: u32 = 16;
    let mut out = Vec::new();
    let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
    for v in [0x2053_4444, 124, 0x100F, SIDE, SIDE, SIDE * 4, 0, 0] {
        put(v);
    }
    for _ in 0..11 {
        put(0);
    }
    for v in [32, 0x41, 0, 32, 0xFF, 0xFF00, 0xFF_0000, 0xFF00_0000, 0x1000, 0, 0, 0, 0] {
        put(v);
    }
    for _ in 0..SIDE * SIDE {
        out.extend_from_slice(&color);
    }
    out
}

/// What a custom model is made of.
pub struct Model<'a> {
    pub label: &'a str,
    /// The shape (.glb) and the picture, files in the mod's folder.
    pub file: Option<&'a str>,
    pub picture: Option<&'a str>,
    pub normal: Option<&'a str>,
    pub shine: Option<&'a str>,
    pub palette: Option<&'a str>,
    pub hide: &'a [(u32, [u32; 8])],
    pub numbers: &'a [(u32, Vec<f32>)],
    /// Keep the base's bumps and shine.
    pub keep_maps: bool,
    /// A copy of the base's model that is changed instead of the base's own.
    pub copy: Option<crate::copy::Copy>,
}

/// Whether the custom shapes and pictures of `pieces` have gone into their copies.
pub fn shaped(state: &Shared, pieces: &[u32]) -> bool {
    state.try_borrow().is_ok_and(|s| {
        pieces.iter().all(|p| {
            s.active.iter().any(|a| a.piece == *p && (a.mesh.is_none() || !a.spots.is_empty()) && (a.images.is_empty() || !a.links.is_empty()))
        })
    })
}

/// Puts `file`'s shape on a piece for as long as `who` wears it.
pub fn wear(g: &Game<'_>, state: &Shared, m: &Model<'_>, piece: u32, variant: u32, who: ScriptHandle) -> Result<(), &'static str> {
    let label = m.label;
    let mut whole = 0;
    let mut mesh = match m.file {
        Some(file) => {
            let data = g.read_mod_file(file).map_err(|_| "the model's file can't be read (at most 16 MB)")?;
            whole = key_of(&data);
            let mesh = geo::read_glb(&data)?;
            viper::log!("mesh: {label}: {} vertices, {} triangles", mesh.positions.len(), mesh.triangles.len());
            Some(mesh)
        }
        None => None,
    };
    let inside = mesh.as_mut().and_then(|m| m.image.take());
    let picture = m.picture.and_then(|p| g.read_mod_file(p).ok()).or(inside);
    let Ok(mut s) = state.try_borrow_mut() else { return Err("busy") };
    let own = |p: Option<&str>| p.and_then(|p| g.read_mod_file(p).ok());
    let (normal, shine, palette) = (own(m.normal), own(m.shine), own(m.palette));
    let mut key = key_of(format!("{:?} {:?} {} {:?}", m.hide, m.numbers, m.keep_maps, m.copy.map(|c| c.id)).as_bytes()) ^ whole;
    for (k, f) in [&picture, &normal, &shine, &palette].into_iter().enumerate() {
        key = key.rotate_left(7) ^ f.as_ref().map_or(k as u64, |f| key_of(f));
    }
    let now = g.now_ms();
    if let Some(a) = s.active.iter_mut().find(|a| a.piece == piece && a.who == who && a.key == key) {
        // It is on already.
        a.until = now + GRACE_MS;
        return Ok(());
    }
    let mut images: Vec<Image> = Vec::new();
    let mut add = |param: u32, file: Option<Vec<u8>>| {
        let Some(file) = file else { return };
        viper::log!("mesh: {label}: a picture of {} bytes", file.len());
        match s.make(file) {
            Some(id) => images.push(Image { param, id, object: 0 }),
            None => viper::log!("mesh: the game didn't take a picture"),
        }
    };
    // The base's own bumps and shine would not fit a new shape.
    let flat = picture.is_some() && !m.keep_maps && mesh.is_some();
    add(COLOR, picture);
    add(PALETTE, palette);
    add(BUMPS, normal.or_else(|| flat.then(|| plain([128, 128, 255, 255]))));
    add(SHINE, shine.or_else(|| flat.then(|| plain([0, 200, 255, 255]))));
    // One shape for a piece, and for a model.
    s.find_names();
    let id = m.copy.map(|c| c.original).or_else(|| catalog::model_of(piece, variant));
    let name = id.and_then(name_of);
    s.active.retain_mut(|a| {
        let same = a.piece == piece || (name.is_some() && a.name.as_deref() == name);
        if same {
            restore(a);
        }
        !same
    });
    s.active.push(Active {
        key,
        label: label.to_string(),
        images,
        marks: Vec::new(),
        cells: Vec::new(),
        swaps: Vec::new(),
        rows_said: false,
        numbers: m.numbers.to_vec(),
        hide: m.hide.to_vec(),
        hidden: Vec::new(),
        links: Vec::new(),
        told: false,
        fresh: false,
        again: None,
        times: 0,
        piece,
        variant,
        who,
        until: g.now_ms() + GRACE_MS,
        mesh,
        copies: Vec::new(),
        name: None,
        spots: Vec::new(),
        copy: m.copy,
        copy_said: false,
    });
    (s.at, s.first) = (LOW, true);
    if core::mem::replace(&mut s.running, true) {
        return Ok(());
    }
    // The game writes a view again whenever more of its texture comes in: the picture is put back
    // on every frame, or the game's shows for a moment.
    let views = state.clone();
    g.every(1, move |_| {
        let Ok(mut s) = views.try_borrow_mut() else { return Ok(Flow::Continue) };
        if s.active.is_empty() {
            return Ok(Flow::Stop);
        }
        s.fresh_copies();
        s.keep_pictures();
        Ok(Flow::Continue)
    });
    let state = state.clone();
    g.every(TICK_MS, move |g| {
        let Ok(mut s) = state.try_borrow_mut() else { return Ok(Flow::Continue) };
        let now = g.now_ms();
        if now >= s.worn + WORN_MS {
            s.worn = now;
            s.find_names();
            s.check_worn(g);
        }
        if now >= s.checked + CHECK_MS {
            s.checked = now;
            s.check_spots(now / CHECK_MS);
        }
        if now >= s.rowed + ROW_MS {
            s.rowed = now;
            s.fill_rows(g);
        }
        s.put_on_again(g);
        if s.active.is_empty() {
            s.running = false;
            return Ok(Flow::Stop);
        }
        s.look();
        Ok(Flow::Continue)
    });
    Ok(())
}

/// The piece's own shape again.
pub fn take_off(state: &Shared, piece: u32) {
    let Ok(mut s) = state.try_borrow_mut() else { return };
    s.active.retain_mut(|a| {
        if a.piece == piece {
            restore(a);
        }
        a.piece != piece
    });
}

/// Puts everything back.
pub fn undo(state: &Shared) {
    if let Ok(mut s) = state.try_borrow_mut() {
        for a in &mut s.active {
            restore(a);
        }
        s.active.clear();
    }
}

/// What to say when a model can't be used.
pub fn why(label: &str, e: &str) -> String {
    format!("{label}: {e}")
}
