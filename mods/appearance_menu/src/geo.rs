//! Reads a glTF binary file (.glb) and builds the vertex and triangle data of a piece from it.
//!
//! The encodings follow OpenRage (github.com/ragetools/openrage, MIT): `geometry_encode.rs` and
//! `streams.rs`.
//!
//! Only plain bytes go in and come out, so this is tested without a game.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

// --- Numbers ---------------------------------------------------------------------------------

type V3 = [f32; 3];

fn sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

fn round(x: f32) -> f32 {
    let t = x as i64 as f32;
    let d = x - t;
    if d >= 0.5 {
        t + 1.0
    } else if d <= -0.5 {
        t - 1.0
    } else {
        t
    }
}

fn round64(x: f64) -> f64 {
    (if x < 0.0 { x - 0.5 } else { x + 0.5 }) as i64 as f64
}

const TAU: f32 = core::f32::consts::TAU;

/// The sine and cosine of `k` of 1024 parts of a turn.
fn sin_cos(k: u32) -> (f32, f32) {
    let x = (k % 1024) as f32 / 1024.0 * TAU;
    let x = if x > core::f32::consts::PI { x - TAU } else { x };
    let x2 = x * x;
    let (mut s, mut c, mut ts, mut tc) = (x, 1.0, x, 1.0);
    for i in 1..9 {
        let i = (2 * i) as f32;
        tc *= -x2 / (i * (i - 1.0));
        ts *= -x2 / (i * (i + 1.0));
        c += tc;
        s += ts;
    }
    (s, c)
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V3) -> V3 {
    let l = sqrt(dot(a, a));
    if l > 1e-12 { a.map(|x| x / l) } else { [0.0, 0.0, 1.0] }
}

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

fn f32_at(b: &[u8], i: usize) -> Option<f32> {
    u32_at(b, i).map(f32::from_bits)
}

// --- JSON ------------------------------------------------------------------------------------

enum Json {
    Other,
    Num(f64),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> Option<()> {
        self.space();
        (self.b.get(self.i) == Some(&c)).then(|| self.i += 1)
    }

    fn text(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return Some(String::from_utf8_lossy(&out).into_owned()),
                b'\\' => {
                    // Names are only shown: an escape's own meaning doesn't matter.
                    out.push(*self.b.get(self.i)?);
                    self.i += 1;
                }
                c => out.push(c),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        if depth > 40 {
            return None;
        }
        self.space();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut out = Vec::new();
                if self.eat(b'}').is_some() {
                    return Some(Json::Obj(out));
                }
                loop {
                    let k = self.text()?;
                    self.eat(b':')?;
                    out.push((k, self.value(depth + 1)?));
                    if self.eat(b',').is_none() {
                        self.eat(b'}')?;
                        return Some(Json::Obj(out));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut out = Vec::new();
                if self.eat(b']').is_some() {
                    return Some(Json::Arr(out));
                }
                loop {
                    out.push(self.value(depth + 1)?);
                    if self.eat(b',').is_none() {
                        self.eat(b']')?;
                        return Some(Json::Arr(out));
                    }
                }
            }
            b'"' => self.text().map(|_| Json::Other),
            c => {
                let from = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) {
                    self.i += 1;
                }
                let word = core::str::from_utf8(&self.b[from..self.i]).ok()?;
                if c == b'-' || c.is_ascii_digit() {
                    return word.parse().ok().map(Json::Num);
                }
                matches!(word, "true" | "false" | "null").then_some(Json::Other)
            }
        }
    }
}

impl Json {
    fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|x| x.0 == k).map(|x| &x.1),
            _ => None,
        }
    }

    fn list(&self, k: &str) -> &[Json] {
        match self.get(k) {
            Some(Json::Arr(v)) => v,
            _ => &[],
        }
    }

    fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }

    fn int(&self, k: &str) -> Option<usize> {
        self.get(k)?.num().filter(|n| *n >= 0.0 && *n < 4e9).map(|n| n as usize)
    }

    fn floats<const N: usize>(&self, k: &str) -> Option<[f32; N]> {
        let l = self.list(k);
        if l.len() != N {
            return None;
        }
        let mut out = [0.0; N];
        for (o, v) in out.iter_mut().zip(l) {
            *o = v.num()? as f32;
        }
        Some(out)
    }
}

// --- glTF ------------------------------------------------------------------------------------

/// Sets of texture coordinates.
pub const UVS: usize = 4;

/// A model: metres, z up, as the game's own.
#[derive(Clone, Default)]
pub struct Mesh {
    pub positions: Vec<V3>,
    pub normals: Vec<V3>,
    /// Texture coordinates 0 to 3 (empty: not given).
    pub uvs: [Vec<[f32; 2]>; UVS],
    pub triangles: Vec<[u32; 3]>,
    /// The picture in the file (PNG or JPEG), if there is one.
    pub image: Option<Vec<u8>>,
    /// The color of each vertex, 0 to 1 (empty: not given). Its blue picks the palette's color.
    pub colors: Vec<[f32; 4]>,
    /// Which part of the file each triangle comes from.
    pub pieces: Vec<u32>,
}

type Matrix = [f32; 16];
const IDENTITY: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[4 * c + r] = (0..4).map(|k| a[4 * k + r] * b[4 * c + k]).sum();
        }
    }
    out
}

fn local(node: &Json) -> Matrix {
    if let Some(m) = node.floats::<16>("matrix") {
        return m;
    }
    let t = node.floats::<3>("translation").unwrap_or([0.0; 3]);
    let [x, y, z, w] = node.floats::<4>("rotation").unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = node.floats::<3>("scale").unwrap_or([1.0; 3]);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = IDENTITY;
    for c in 0..3 {
        for k in 0..3 {
            m[4 * c + k] = r[c][k] * s[c];
        }
        m[12 + c] = t[c];
    }
    m
}

struct Glb<'a> {
    json: &'a Json,
    bin: &'a [u8],
    /// Counts the parts of the file.
    piece: u32,
}

impl Glb<'_> {
    /// The values of an accessor, `N` a row.
    fn rows<const N: usize>(&self, index: usize) -> Option<Vec<[f32; N]>> {
        let a = self.json.list("accessors").get(index)?;
        if a.get("sparse").is_some() {
            return None;
        }
        let view = self.json.list("bufferViews").get(a.int("bufferView")?)?;
        if view.int("buffer").unwrap_or(0) != 0 {
            return None;
        }
        let (kind, n) = (a.int("componentType")?, a.int("count")?);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return None,
        };
        let start = view.int("byteOffset").unwrap_or(0) + a.int("byteOffset").unwrap_or(0);
        let stride = view.int("byteStride").unwrap_or(size * N);
        let last = n.checked_sub(1)?.checked_mul(stride)?.checked_add(start)?.checked_add(size * N)?;
        if last > self.bin.len() {
            return None;
        }
        let one = |at: usize| -> f32 {
            let b = &self.bin[at..at + size];
            match kind {
                5120 => b[0] as i8 as f32 / 127.0,
                5121 => b[0] as f32 / 255.0,
                5122 => i16::from_le_bytes([b[0], b[1]]) as f32 / 32767.0,
                5123 => u16::from_le_bytes([b[0], b[1]]) as f32 / 65535.0,
                _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            }
        };
        Some((0..n).map(|i| core::array::from_fn(|k| one(start + stride * i + size * k))).collect())
    }

    fn indices(&self, index: usize) -> Option<Vec<u32>> {
        let a = self.json.list("accessors").get(index)?;
        let view = self.json.list("bufferViews").get(a.int("bufferView")?)?;
        let n = a.int("count")?;
        let start = view.int("byteOffset").unwrap_or(0) + a.int("byteOffset").unwrap_or(0);
        (0..n)
            .map(|i| match a.int("componentType")? {
                5121 => self.bin.get(start + i).map(|b| u32::from(*b)),
                5123 => u16_at(self.bin, start + 2 * i).map(u32::from),
                5125 => u32_at(self.bin, start + 4 * i),
                _ => None,
            })
            .collect()
    }

    /// The color picture of a material, if the file holds it.
    fn image(&self, material: usize) -> Option<Vec<u8>> {
        let m = self.json.list("materials").get(material)?;
        let t = m.get("pbrMetallicRoughness")?.get("baseColorTexture")?.int("index")?;
        let i = self.json.list("textures").get(t)?.int("source")?;
        let view = self.json.list("bufferViews").get(self.json.list("images").get(i)?.int("bufferView")?)?;
        let at = view.int("byteOffset").unwrap_or(0);
        self.bin.get(at..at.checked_add(view.int("byteLength")?)?).map(|b| b.to_vec())
    }

    fn mesh(&mut self, out: &mut Mesh, node: &Json, world: &Matrix) -> Result<(), &'static str> {
        let Some(index) = node.int("mesh") else { return Ok(()) };
        // A skinned mesh is in the skeleton's space already.
        let world = if node.get("skin").is_some() { &IDENTITY } else { world };
        let mesh = self.json.list("meshes").get(index).ok_or("a node names a mesh that isn't there")?;
        for p in mesh.list("primitives") {
            if p.int("mode").unwrap_or(4) != 4 {
                continue;
            }
            if p.get("extensions").is_some_and(|e| e.get("KHR_draco_mesh_compression").is_some()) {
                return Err("the file is compressed: export it without compression");
            }
            self.piece += 1;
            let at = p.get("attributes").ok_or("a mesh has no vertices")?;
            let pos = at.int("POSITION").and_then(|i| self.rows::<3>(i)).ok_or("the vertices can't be read")?;
            let n = pos.len();
            let normals = at.int("NORMAL").and_then(|i| self.rows::<3>(i)).filter(|v| v.len() == n);
            let first = out.positions.len() as u32;
            if out.image.is_none() {
                out.image = p.int("material").and_then(|m| self.image(m));
            }
            let turn = |v: V3, w: f32| -> V3 {
                let q: V3 = core::array::from_fn(|r| world[r] * v[0] + world[4 + r] * v[1] + world[8 + r] * v[2] + world[12 + r] * w);
                // glTF is y up.
                [q[0], -q[2], q[1]]
            };
            out.positions.extend(pos.iter().map(|v| turn(*v, 1.0)));
            match normals {
                Some(v) => out.normals.extend(v.iter().map(|v| unit(turn(*v, 0.0)))),
                None => out.normals.extend(core::iter::repeat_n([0.0; 3], n)),
            }
            // Blender names it COLOR_0; the game's own exports, _COLOR0.
            let colors = ["COLOR_0", "_COLOR0"].iter().find_map(|n| at.int(n)).and_then(|i| self.rows::<4>(i)).filter(|v| v.len() == n);
            match colors {
                Some(v) if out.colors.len() == first as usize => out.colors.extend(v),
                _ => {}
            }
            for (k, name) in ["TEXCOORD_0", "TEXCOORD_1", "TEXCOORD_2", "TEXCOORD_3"].into_iter().enumerate() {
                let uv = at.int(name).and_then(|i| self.rows::<2>(i)).filter(|v| v.len() == n);
                match uv {
                    Some(v) if out.uvs[k].len() == first as usize => out.uvs[k].extend(v),
                    _ => {}
                }
            }
            let idx = match p.int("indices") {
                Some(i) => self.indices(i).ok_or("the triangles can't be read")?,
                None => (0..n as u32).collect(),
            };
            for t in idx.chunks_exact(3) {
                if t.iter().any(|i| *i as usize >= n) {
                    return Err("a triangle names a vertex that isn't there");
                }
                if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                    out.triangles.push([first + t[0], first + t[1], first + t[2]]);
                    out.pieces.push(self.piece);
                }
            }
        }
        Ok(())
    }

    fn node(&mut self, out: &mut Mesh, index: usize, above: &Matrix, depth: usize) -> Result<(), &'static str> {
        if depth > 200 {
            return Err("the file's nodes go round in a circle");
        }
        let node = self.json.list("nodes").get(index).ok_or("a node isn't there")?;
        let world = mul(above, &local(node));
        self.mesh(out, node, &world)?;
        for c in node.list("children") {
            if let Some(c) = c.num() {
                self.node(out, c as usize, &world, depth + 1)?;
            }
        }
        Ok(())
    }
}

pub fn read_glb(b: &[u8]) -> Result<Mesh, &'static str> {
    if b.get(..4) != Some(b"glTF") || u32_at(b, 4) != Some(2) {
        return Err("this is not a .glb file");
    }
    let n = u32_at(b, 12).unwrap_or(0) as usize;
    let text = b.get(20..20usize.saturating_add(n)).ok_or("the file is cut off")?;
    let json = Parser { b: text, i: 0 }.value(0).ok_or("the file can't be read")?;
    let len = u32_at(b, 20 + n).unwrap_or(0) as usize;
    let bin = b.get(28 + n..(28 + n).saturating_add(len)).ok_or("the file has no data")?;
    let mut g = Glb { json: &json, bin, piece: 0 };
    let mut out = Mesh::default();
    let scene = json.list("scenes").get(json.int("scene").unwrap_or(0));
    let mut roots: Vec<usize> = Vec::new();
    if let Some(s) = scene {
        roots.extend(s.list("nodes").iter().filter_map(|n| n.num()).map(|n| n as usize));
    }
    for r in roots {
        g.node(&mut out, r, &IDENTITY, 0)?;
    }
    if out.triangles.is_empty() {
        return Err("the file has no triangles");
    }
    if out.positions.iter().flatten().any(|x| !x.is_finite() || !(-100.0..100.0).contains(x)) {
        return Err("a vertex is too far away");
    }
    for uv in &mut out.uvs {
        if uv.len() != out.positions.len() {
            uv.clear();
        }
    }
    if out.colors.len() != out.positions.len() {
        out.colors.clear();
    }
    if out.normals.iter().any(|n| dot(*n, *n) < 0.5) {
        out.normals = normals(&out.positions, &out.triangles);
    }
    Ok(out)
}

fn normals(pos: &[V3], tri: &[[u32; 3]]) -> Vec<V3> {
    let mut out = vec![[0.0f32; 3]; pos.len()];
    for t in tri {
        let [a, b, c] = t.map(|i| pos[i as usize]);
        let n = cross(sub(b, a), sub(c, a));
        for i in t {
            let o = &mut out[*i as usize];
            *o = core::array::from_fn(|k| o[k] + n[k]);
        }
    }
    out.into_iter().map(unit).collect()
}

// --- Fewer vertices --------------------------------------------------------------------------

fn bounds(p: &[V3]) -> (V3, V3) {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in p {
        for a in 0..3 {
            lo[a] = lo[a].min(v[a]);
            hi[a] = hi[a].max(v[a]);
        }
    }
    (lo, hi)
}

/// The mesh without vertices no triangle uses, and with vertices in the same small cell (and on the
/// same part of the texture) made one. `cells`: along the longest side; 0: none are joined.
fn simpler(m: &Mesh, cells: u32, seams: bool) -> Mesh {
    let (lo, hi) = bounds(&m.positions);
    let side = (0..3).map(|a| hi[a] - lo[a]).fold(1e-6, f32::max);
    let uv = !m.uvs[0].is_empty();
    let mut map: BTreeMap<[i32; 6], u32> = BTreeMap::new();
    let mut new = vec![u32::MAX; m.positions.len()];
    let mut out = Mesh::default();
    for t in &m.triangles {
        let mut u = [0u32; 3];
        for (o, i) in u.iter_mut().zip(t) {
            let i = *i as usize;
            if new[i] == u32::MAX {
                let mut add = || {
                    out.positions.push(m.positions[i]);
                    out.normals.push(m.normals[i]);
                    for k in 0..UVS {
                        if let Some(v) = m.uvs[k].get(i) {
                            out.uvs[k].push(*v);
                        }
                    }
                    if let Some(c) = m.colors.get(i) {
                        out.colors.push(*c);
                    }
                    out.positions.len() as u32 - 1
                };
                new[i] = if cells == 0 {
                    add()
                } else {
                    let p = m.positions[i];
                    let c = |a: usize| ((p[a] - lo[a]) / side * cells as f32) as i32;
                    // A seam stays one, and so do the two sides of thin cloth.
                    let s = if uv && seams { m.uvs[0][i].map(|x| (x * 16.0) as i32) } else { [0, 0] };
                    let n = m.normals[i];
                    let face = if seams { (0..3).fold(0, |f, a| f | i32::from(n[a] > 0.0) << a) } else { 0 };
                    *map.entry([c(0), c(1), c(2), s[0], s[1], face]).or_insert_with(add)
                };
            }
            *o = new[i];
        }
        if u[0] != u[1] && u[1] != u[2] && u[0] != u[2] {
            out.triangles.push(u);
        }
    }
    out
}

// --- Triangles -------------------------------------------------------------------------------

const MOST: usize = 128;

#[derive(Default)]
struct Meshlet {
    vertices: Vec<u32>,
    triangles: Vec<[u8; 3]>,
}

/// Groups of at most 128 vertices and triangles that lie together.
fn meshlets(n: usize, tri: &[[u32; 3]]) -> Vec<Meshlet> {
    let mut of: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (k, t) in tri.iter().enumerate() {
        for i in t {
            of[*i as usize].push(k as u32);
        }
    }
    let mut used = vec![false; tri.len()];
    // Where a vertex is in the open group: group number and place.
    let mut place = vec![(u32::MAX, 0u8); n];
    let mut out: Vec<Meshlet> = Vec::new();
    let mut next = 0;
    loop {
        while next < tri.len() && used[next] {
            next += 1;
        }
        if next == tri.len() {
            return out;
        }
        let group = out.len() as u32;
        let mut m = Meshlet::default();
        let mut near: Vec<u32> = vec![next as u32];
        while m.triangles.len() < MOST {
            // The neighbour that adds the fewest vertices.
            let mut best: Option<(usize, u32)> = None;
            near.retain(|k| !used[*k as usize]);
            for k in &near {
                let new = tri[*k as usize].iter().filter(|i| place[**i as usize].0 != group).count();
                if best.is_none_or(|b| new < b.0) {
                    best = Some((new, *k));
                    if new == 0 {
                        break;
                    }
                }
            }
            let Some((new, k)) = best else {
                // Nothing more lies next to it: the next loose part.
                while next < tri.len() && used[next] {
                    next += 1;
                }
                if next == tri.len() {
                    break;
                }
                near.push(next as u32);
                continue;
            };
            if m.vertices.len() + new > MOST {
                break;
            }
            used[k as usize] = true;
            let t = tri[k as usize].map(|i| {
                let p = &mut place[i as usize];
                if p.0 != group {
                    *p = (group, m.vertices.len() as u8);
                    m.vertices.push(i);
                    near.extend(of[i as usize].iter().filter(|k| !used[**k as usize]));
                }
                p.1
            });
            m.triangles.push(t);
            near.sort_unstable();
            near.dedup();
        }
        out.push(m);
    }
}

/// The bits of a half float not under `x`.
fn half_up(x: f32) -> u16 {
    let x = x.max(0.0);
    if x < 6.104e-5 {
        return (x / 5.960_464_5e-8) as u16 + 1;
    }
    let b = x.to_bits();
    let e = (b >> 23) as i32 - 127 + 15;
    if e >= 30 {
        return 0x7BFF;
    }
    (((e as u32) << 10 | (b >> 13) & 0x3FF) + 1) as u16
}

fn floor(x: f32) -> f32 {
    let t = x as i64 as f32;
    if t > x { t - 1.0 } else { t }
}

/// A group's sphere: radius, then centre on a grid of 1/16 m.
fn sphere(points: &[V3]) -> (u32, u32, u32) {
    let (lo, hi) = bounds(points);
    let f: V3 = core::array::from_fn(|a| (2048.0 + floor((lo[a] + hi[a]) * 0.5 * 16.0)).clamp(0.0, 4095.0));
    let c = f.map(|f| (f - 2048.0) / 16.0);
    let r = points.iter().map(|p| dot(sub(*p, c), sub(*p, c))).fold(0.0, f32::max);
    let [x, y, z] = f.map(|f| f as u32);
    (u32::from(half_up(sqrt(r) * 1.001)) << 16, x | y << 12, z)
}

fn index_words(groups: &[Meshlet], pos: &[V3]) -> Option<Vec<u32>> {
    let m = groups.len();
    let t: usize = groups.iter().map(|g| g.triangles.len()).sum();
    let list: usize = groups.iter().map(|g| g.vertices.len()).sum();
    if m > 0xFFFF || list > 0xFFFF || t > 0xFFFF {
        return None;
    }
    let mut w = vec![0x8000_0000 | m as u32, t as u32, list as u32];
    let (mut v0, mut t0) = (0, 0);
    for g in groups {
        let points: Vec<V3> = g.vertices.iter().map(|v| pos[*v as usize]).collect();
        let (radius, centre, z) = sphere(&points);
        let counts = (g.vertices.len() as u32 - 1) | (g.triangles.len() as u32 - 1) << 7;
        w.extend([counts | radius, v0 | t0 << 16, centre, z]);
        v0 += g.vertices.len() as u32;
        t0 += g.triangles.len() as u32;
    }
    for (k, g) in groups.iter().enumerate() {
        let tag = (k as u32 & 0x7FF) << 21;
        w.extend(g.triangles.iter().map(|[a, b, c]| u32::from(*a) | u32::from(*b) << 7 | u32::from(*c) << 14 | tag));
    }
    let all: Vec<u32> = groups.iter().flat_map(|g| g.vertices.iter().copied()).collect();
    w.extend(all.chunks(2).map(|p| p[0] | p.get(1).copied().unwrap_or(0) << 16));
    w.resize(w.len().next_multiple_of(4), 0);
    Some(w)
}

/// The triangles of index data: `None` if it isn't as expected.
pub fn triangles(ib: &[u8]) -> Option<Vec<[u32; 3]>> {
    let head = u32_at(ib, 0)?;
    if head >> 30 != 2 {
        return None;
    }
    let (m, t, list) = ((head & 0xFFFF) as usize, u32_at(ib, 4)? as usize, u32_at(ib, 8)? as usize);
    if t > 0xFFFF || list > 0xFFFF {
        return None;
    }
    let at = 4 * (3 + 4 * m + t);
    let mut out = Vec::with_capacity(t);
    for k in 0..m {
        let r = 12 + 16 * k;
        let (counts, starts) = (u32_at(ib, r)?, u32_at(ib, r + 4)?);
        let (v0, t0) = ((starts & 0xFFFF) as usize, (starts >> 16) as usize);
        for i in 0..((counts >> 7 & 0x7F) + 1) as usize {
            let x = u32_at(ib, 4 * (3 + 4 * m + t0 + i))?;
            let mut tri = [0; 3];
            for (c, o) in tri.iter_mut().enumerate() {
                *o = u32::from(u16_at(ib, at + 2 * (v0 + (x >> (7 * c) & 0x7F) as usize))?);
            }
            out.push(tri);
        }
    }
    Some(out)
}

// --- Vertices --------------------------------------------------------------------------------

const SLOTS: usize = 23;
const SLOT_POSITION: usize = 0;
const SLOT_NORMAL: usize = 2;
const SLOT_UV: [usize; UVS] = [3, 4, 14, 15];
const SLOT_COLOR: usize = 1;
const BLOCK: usize = 0x60;
const HEADER: usize = 0x80;
const LANES: [f64; 3] = [16_777_215.0, 16_777_215.0, 65_535.0];
/// The axis each lane gives, by the block's axis word.
const AXES: [[usize; 3]; 3] = [[2, 1, 0], [2, 0, 1], [0, 1, 2]];

/// One kind of data of all vertices.
#[derive(Clone, Copy)]
struct Stream {
    slot: usize,
    code: u8,
    at: usize,
    stride: usize,
}

/// The vertex count, and where each kind of data lies.
fn streams(vb: &[u8]) -> Option<(usize, Vec<Stream>)> {
    if u32_at(vb, 0x5C)? != 0x200 || f32_at(vb, 0x7C)? != 4.0 {
        return None;
    }
    let mut s: Vec<Stream> = Vec::new();
    for slot in 0..SLOTS {
        let w = u32_at(vb, 4 * slot)?;
        if w != 0 {
            s.push(Stream { slot, code: w as u8, at: (w >> 8) as usize * 2, stride: ((w & 0xFF) >> 5) as usize * 4 });
        }
    }
    s.sort_by_key(|s| s.at);
    let end = |k: usize, s: &[Stream]| s.get(k + 1).map_or(vb.len(), |n| n.at);
    let p = s.iter().position(|s| s.slot == SLOT_POSITION && s.code == 0x42)?;
    let n = (end(p, &s).checked_sub(s[p].at)?) / 8;
    if n == 0 || n > 0xFFFF {
        return None;
    }
    for k in 0..s.len() {
        let room = end(k, &s).checked_sub(s[k].at)?;
        if s[k].stride == 0 {
            s[k].stride = if room / n >= 2 { 2 } else { 1 };
        }
        if room < s[k].stride * n {
            return None;
        }
    }
    Some((n, s))
}

fn decode(vb: &[u8], at: usize, n: usize) -> Option<Vec<V3>> {
    let axes = *AXES.get(u32_at(vb, 0x6C)? as usize)?;
    let mut o = [0.0f32; 3];
    let mut s = [0.0f32; 3];
    for l in 0..3 {
        o[l] = f32_at(vb, BLOCK + 4 * l)?;
        s[l] = f32_at(vb, 0x70 + 4 * l)?;
    }
    (0..n)
        .map(|i| {
            let (lo, hi) = (u32_at(vb, at + 8 * i)?, u32_at(vb, at + 8 * i + 4)?);
            let q = [lo >> 8, (hi & 0xFFFF) << 8 | lo & 0xFF, hi >> 16];
            let mut p = [0.0; 3];
            for l in 0..3 {
                p[axes[l]] = (f64::from(o[l]) + f64::from(q[l]) * f64::from(s[l])) as f32;
            }
            Some(p)
        })
        .collect()
}

/// The positions and triangles of a piece's data, for checks.
pub fn read(vb: &[u8], ib: &[u8]) -> Option<(Vec<V3>, Vec<[u32; 3]>)> {
    let (n, s) = streams(vb)?;
    let at = s.iter().find(|s| s.slot == SLOT_POSITION)?.at;
    Some((decode(vb, at, n)?, triangles(ib)?))
}

fn unorm(x: f32) -> u32 {
    round((x + 1.0) * 511.5).clamp(0.0, 1023.0) as u32
}

fn lane(w: u32, at: u32) -> f32 {
    (w >> at & 0x3FF) as f32 / 511.5 - 1.0
}

fn octahedral(x: f32, y: f32) -> V3 {
    let z = 1.0 - x.abs() - y.abs();
    let one = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    unit(if z < 0.0 { [(1.0 - y.abs()) * one(x), (1.0 - x.abs()) * one(y), z] } else { [x, y, z] })
}

/// A normal and tangent in one word: the normal in two lanes, the tangent as an angle about it.
fn frame(n: V3, t: V3, right: bool) -> u32 {
    let sum = n[0].abs() + n[1].abs() + n[2].abs();
    let p = n.map(|x| x / sum.max(1e-6));
    let one = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    let [x, y] = if p[2] < 0.0 { [(1.0 - p[1].abs()) * one(p[0]), (1.0 - p[0].abs()) * one(p[1])] } else { [p[0], p[1]] };
    let base = unorm(x) | unorm(y) << 10 | 1 << 31;
    let n = octahedral(lane(base, 0), lane(base, 10));
    let s = one(n[2]);
    let a = -1.0 / (s + n[2]);
    let b = n[0] * n[1] * a;
    let (b1, b2) = ([1.0 + s * n[0] * n[0] * a, s * b, -s * n[0]], [b, s + n[1] * n[1] * a, -n[1]]);
    // The angle whose tangent is nearest, coarse and then fine.
    let (u, v) = (dot(t, b1), dot(t, b2));
    let fit = |k: u32| {
        let (sin, cos) = sin_cos(k);
        cos * u - sin * v
    };
    let mut best = (0..32).map(|k| k * 32).fold(0, |b, k| if fit(k) > fit(b) { k } else { b });
    for step in [16, 8, 4, 2, 1] {
        for k in [best + 1024 - step, best + step] {
            let k = k % 1024;
            if fit(k) > fit(best) {
                best = k;
            }
        }
    }
    base | best << 20 | u32::from(right) << 30
}

/// Each vertex's tangent, and whether the texture is not mirrored there.
fn tangents(m: &Mesh) -> Vec<(V3, bool)> {
    let mut t = vec![[0.0f32; 3]; m.positions.len()];
    let mut b = t.clone();
    if !m.uvs[0].is_empty() {
        for tri in &m.triangles {
            let [p0, p1, p2] = tri.map(|i| m.positions[i as usize]);
            let [w0, w1, w2] = tri.map(|i| m.uvs[0][i as usize]);
            let (e1, e2) = (sub(p1, p0), sub(p2, p0));
            let (d1, d2) = ([w1[0] - w0[0], w1[1] - w0[1]], [w2[0] - w0[0], w2[1] - w0[1]]);
            let det = d1[0] * d2[1] - d2[0] * d1[1];
            if det.abs() < 1e-12 {
                continue;
            }
            for i in tri {
                let i = *i as usize;
                for a in 0..3 {
                    t[i][a] += (e1[a] * d2[1] - e2[a] * d1[1]) / det;
                    b[i][a] += (e2[a] * d1[0] - e1[a] * d2[0]) / det;
                }
            }
        }
    }
    (0..t.len())
        .map(|i| {
            let n = m.normals[i];
            let along = dot(n, t[i]);
            let flat: V3 = core::array::from_fn(|a| t[i][a] - n[a] * along);
            let flat = if dot(flat, flat) < 1e-12 {
                cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] })
            } else {
                flat
            };
            let flat = unit(flat);
            (flat, dot(cross(n, flat), b[i]) > 0.0)
        })
        .collect()
}

fn put(out: &mut [u8], at: usize, b: &[u8]) {
    out[at..at + b.len()].copy_from_slice(b);
}

/// The vertices of `m` in the place of those of `vb`; what `m` doesn't say comes from the nearest
/// old vertex (so the new shape moves with the body as the old one did).
fn vertex_data(vb: &[u8], m: &Mesh) -> Option<Vec<u8>> {
    let (n, all) = streams(vb)?;
    let at = all.iter().find(|s| s.slot == SLOT_POSITION)?.at;
    let old = decode(vb, at, n)?;
    if m.positions.len() > n {
        return None;
    }
    let mut out = vb.to_vec();
    let tangents = tangents(m);

    // The numbers positions are kept in: the old ones if the new shape fits them.
    let (lo, hi) = bounds(&m.positions);
    let axis = u32_at(vb, 0x6C)? as usize;
    let mut origin = [0.0f32; 3];
    let mut step = [0.0f32; 3];
    for l in 0..3 {
        origin[l] = f32_at(vb, BLOCK + 4 * l)?;
        step[l] = f32_at(vb, 0x70 + 4 * l)?;
    }
    let axes = *AXES.get(axis)?;
    let fits = (0..3).all(|l| {
        let a = axes[l];
        lo[a] >= origin[l] - 1e-4 && f64::from(hi[a]) <= f64::from(origin[l]) + f64::from(step[l]) * LANES[l] + 1e-4
    });
    if !fits {
        let (lo2, hi2) = bounds(&old);
        for l in 0..3 {
            let a = axes[l];
            let (lo, hi) = (lo[a].min(lo2[a]), hi[a].max(hi2[a]));
            origin[l] = lo;
            step[l] = (f64::from((hi - lo).max(1e-6)) / LANES[l]) as f32;
            put(&mut out, BLOCK + 4 * l, &origin[l].to_le_bytes());
            put(&mut out, 0x70 + 4 * l, &step[l].to_le_bytes());
        }
    }

    for i in 0..n {
        // Vertices left over: no triangle uses them, but they keep a sensible place.
        let i2 = i.min(m.positions.len() - 1);
        let p = m.positions[i2];
        if i == i2 {
            let mut near = (f32::MAX, 0);
            for (k, o) in old.iter().enumerate() {
                let d = sub(*o, p);
                let d = dot(d, d);
                if d < near.0 {
                    near = (d, k);
                }
            }
            for s in &all {
                let from = s.at + s.stride * near.1;
                put(&mut out, s.at + s.stride * i, &vb[from..from + s.stride]);
            }
        } else {
            for s in &all {
                let from = s.at + s.stride * i2;
                out.copy_within(from..from + s.stride, s.at + s.stride * i);
            }
            continue;
        }
        let mut q = [0u32; 3];
        for l in 0..3 {
            let x = (f64::from(p[axes[l]]) - f64::from(origin[l])) / f64::from(step[l]);
            q[l] = round64(x).clamp(0.0, LANES[l]) as u32;
        }
        put(&mut out, at + 8 * i, &(q[0] << 8 | q[1] & 0xFF).to_le_bytes());
        put(&mut out, at + 8 * i + 4, &(q[1] >> 8 | q[2] << 16).to_le_bytes());
        for s in &all {
            let to = s.at + s.stride * i;
            if let Some(c) = m.colors.get(i).filter(|_| s.slot == SLOT_COLOR && s.stride == 4) {
                put(&mut out, to, &c.map(|x| round(x * 255.0).clamp(0.0, 255.0) as u8));
            }
            if s.slot == SLOT_NORMAL && s.code == 0x21 {
                let (t, right) = tangents[i];
                put(&mut out, to, &frame(m.normals[i], t, right).to_le_bytes());
            }
            for k in 0..UVS {
                let Some(uv) = m.uvs[k].get(i).filter(|_| s.slot == SLOT_UV[k]) else { continue };
                match s.code {
                    0x28 => {
                        for (c, x) in uv.iter().enumerate() {
                            let x = round(x * 8192.0).clamp(-32768.0, 32767.0) as i16;
                            put(&mut out, to + 2 * c, &x.to_le_bytes());
                        }
                    }
                    0x42 => {
                        put(&mut out, to, &uv[0].to_le_bytes());
                        put(&mut out, to + 4, &uv[1].to_le_bytes());
                    }
                    _ => {}
                }
            }
        }
    }
    Some(out)
}

/// New data for a piece, no longer than the old.
pub struct Built {
    pub vertices: Vec<u8>,
    pub index: Vec<u8>,
    /// Groups, triangles and vertex list entries.
    pub counts: [u32; 3],
}

/// `m` as data that fits in the place of `vb` and `ib`; made simpler until it does.
pub fn build(vb: &[u8], ib: &[u8], m: &Mesh) -> Option<Built> {
    let (n, _) = streams(vb)?;
    triangles(ib)?;
    let attempt = |cells: u32, seams: bool| -> Option<(Mesh, Vec<Meshlet>, Vec<u32>)> {
        let s = simpler(m, cells, seams);
        if s.positions.len() > n || s.triangles.is_empty() {
            return None;
        }
        let g = meshlets(s.positions.len(), &s.triangles);
        let w = index_words(&g, &s.positions)?;
        (4 * w.len() <= ib.len()).then_some((s, g, w))
    };
    // The finest grid that fits; without the seams only if there is no other way.
    let finest = |seams: bool| {
        let (mut low, mut high, mut best) = (4, 400, None);
        while low <= high {
            let mid = (low + high) / 2;
            match attempt(mid, seams) {
                Some(x) => {
                    best = Some(x);
                    low = mid + 1;
                }
                None => high = mid - 1,
            }
        }
        best.filter(|_| !seams || high >= 24)
    };
    let (s, g, words) = attempt(0, true).or_else(|| finest(true)).or_else(|| finest(false))?;
    let vertices = vertex_data(vb, &s)?;
    let mut index: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    index.resize(ib.len(), 0);
    let list = g.iter().map(|g| g.vertices.len() as u32).sum();
    let counts = [g.len() as u32, s.triangles.len() as u32, list];
    Some(Built { vertices, index, counts })
}

/// `m` in parts: each triangle goes to the part that is nearest to it.
pub fn split(m: &Mesh, parts: &[Vec<V3>]) -> Vec<Mesh> {
    if parts.len() == 1 {
        return vec![m.clone()];
    }
    // The part nearest to each triangle.
    let mut to: Vec<usize> = m
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let mid: V3 = core::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.0);
            let mut best = (f32::MAX, 0);
            for (k, p) in parts.iter().enumerate() {
                for v in p {
                    let d = sub(*v, mid);
                    let d = dot(d, d);
                    if d < best.0 {
                        best = (d, k);
                    }
                }
            }
            best.1
        })
        .collect();
    // A part of the file goes whole where most of it is, if there is room: the game's own models
    // come in the same parts, and a part cut in two needs more vertices than it has.
    if m.pieces.len() == m.triangles.len() {
        let mut pieces: Vec<u32> = m.pieces.clone();
        pieces.sort_unstable();
        pieces.dedup();
        let verts_of = |piece: u32| {
            let mut v: Vec<u32> = (0..m.triangles.len()).filter(|&t| m.pieces[t] == piece).flat_map(|t| m.triangles[t]).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let sets: Vec<Vec<u32>> = pieces.iter().map(|p| verts_of(*p)).collect();
        // How far a part of the file is from each part of the game: the mean distance of a few of its
        // vertices to the nearest vertex there.
        let mut costs: Vec<(f32, usize, usize)> = Vec::new();
        for (a, set) in sets.iter().enumerate() {
            let step = (set.len() / 48).max(1);
            for (k, part) in parts.iter().enumerate() {
                let mut sum = 0.0;
                let mut n = 0;
                for v in set.iter().step_by(step) {
                    let p = m.positions[*v as usize];
                    sum += part.iter().map(|q| dot(sub(*q, p), sub(*q, p))).fold(f32::MAX, f32::min);
                    n += 1;
                }
                costs.push((sum / n.max(1) as f32, a, k));
            }
        }
        costs.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(core::cmp::Ordering::Equal));
        let (mut used, mut placed) = (vec![0usize; parts.len()], vec![false; sets.len()]);
        for (_, a, k) in costs {
            if placed[a] || used[k] + sets[a].len() > parts[k].len() {
                continue;
            }
            placed[a] = true;
            used[k] += sets[a].len();
            for t in 0..m.triangles.len() {
                if m.pieces[t] == pieces[a] {
                    to[t] = k;
                }
            }
        }
    }
    let mut out: Vec<Mesh> = parts.iter().map(|_| Mesh::default()).collect();
    let mut maps: Vec<BTreeMap<u32, u32>> = vec![BTreeMap::new(); parts.len()];
    for (t, &k) in m.triangles.iter().zip(&to) {
        let best = (0.0f32, k);
        let (o, map) = (&mut out[best.1], &mut maps[best.1]);
        let u = t.map(|i| {
            *map.entry(i).or_insert_with(|| {
                let i = i as usize;
                o.positions.push(m.positions[i]);
                o.normals.push(m.normals[i]);
                for k in 0..UVS {
                    if let Some(v) = m.uvs[k].get(i) {
                        o.uvs[k].push(*v);
                    }
                }
                if let Some(c) = m.colors.get(i) {
                    o.colors.push(*c);
                }
                o.positions.len() as u32 - 1
            })
        });
        o.triangles.push(u);
    }
    out
}

/// The smallest header of vertex data.
pub const LEAST: usize = HEADER;
