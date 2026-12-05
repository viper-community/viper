//! The clothing sets of NPC models: the game lists a piece only while a set that has it is loaded.
//!
//! * The **collector** loads every model group's sets one at a time, far above the map where nothing
//!   else comes in, and writes down which set brings which pieces. It can be paused and goes on where
//!   it stopped; a set that closed the game is skipped the next time.
//! * The **cache** is what it wrote, so the wardrobe can list those pieces.
//! * [`start`], [`ready`] and [`stop`] load a set again when one of its pieces is put on.
//!
//! The mod ships with one finished collection ([`BUILT_IN`]); collecting again is for debugging, and
//! its results go over the built-in ones.
//!
//! Files, in the mod's folder: `rescan_state.txt` (`next job|jobs|running, paused or done`) and
//! `rescan_<part>.txt` (`S job model set`, then a `P piece kind body styles` line for each piece).
//!
//! The game functions used are checked by their first bytes before any is called.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::{Flow, Game, Model, Result, ScriptHandle, Vec3};
use viper_rt::command::{self as raw, Args};
use viper_rt::engine;
use viper_rt::layout::game as cmd;
use viper_rt::link::game_addr;

use crate::catalog::{self, Raw};
use crate::window;

/// `List* (u64 model hash)`: a model's sets.
const LIST_OF: (u32, [u8; 16]) =
    (0x00FB_4C70, [0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8b, 0x3d, 0xc2, 0x49, 0x8f, 0x06, 0x48, 0x85]);
/// `(Key* out, u32 model id, u32 set)`: the key a set is asked for by.
const KEY_OF: (u32, [u8; 16]) =
    (0x0075_E940, [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0xb8, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xff, 0x44]);
/// The model request, which takes a set's key.
const REQUEST: (u32, [u8; 16]) =
    (0x007A_0F90, [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38]);

const HEIGHT: f32 = 1_500.0;
/// The list must be quiet this long before the first set (at most [`START_MS`]).
const QUIET_MS: u64 = 15_000;
const START_MS: u64 = 90_000;
/// How long a set may take to load.
const LOAD_MS: u64 = 12_000;
/// A loaded set is done when nothing came for this long.
const SETTLE_MS: u64 = 600;
const HOME_MS: u64 = 8_000;
/// Sets tried per model group, spread over its list.
const ROUNDS: usize = 3;
/// A later round ends early if this many sets bring fewer than [`WORTH`] pieces.
const TRIAL: usize = 100;
const WORTH: usize = 30;
/// Jobs per results file, and how often it is written.
const PART: usize = 50;
const SAVE_EVERY: usize = 1;
const STATE: &str = "rescan_state.txt";
/// The collection the mod ships with.
static BUILT_IN: &[u8] = include_bytes!("npc_cache.bin");

/// A set's key, as the game keeps it (12 bytes).
#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
struct Key([u32; 4]);

/// Where a piece comes from.
#[derive(Clone, Copy)]
pub struct Source {
    pub model: Model,
    pub set: u32,
}

fn supported() -> bool {
    [LIST_OF, KEY_OF, REQUEST].iter().all(|(rva, want)| catalog::code_is(*rva, want))
}

fn key_for(model: Model, set: u32) -> Option<(u32, Key)> {
    let id = engine::lookup_model(model.hash())?.id;
    let mut key = Key::default();
    // SAFETY: the function's first bytes were checked; it fills 12 bytes of our own block.
    let f: extern "C" fn(*mut Key, u32, u32) -> usize = unsafe { core::mem::transmute(game_addr(KEY_OF.0)) };
    f(&mut key, id, set);
    (key.0[0] != 0).then_some((id, key))
}

fn request(id: u32, key: &Key) -> u16 {
    #[repr(C, align(16))]
    struct Zero([u8; 16]);
    type F = extern "C" fn(*mut u16, *const u32, *const Key, *const u32, u8, u8, u8, *const Zero);
    // SAFETY: checked as above; the call is the one VIper makes for a model, with a key.
    let f: F = unsafe { core::mem::transmute(game_addr(REQUEST.0)) };
    let (mut word, zero, extra) = (0u16, 0u32, Zero([0; 16]));
    // The last flag asks for the clothes too; VIper's own model request leaves it off.
    f(&mut word, &id, key, &zero, cmd::model_request::FLAGS_SCRIPT, 1, 1, &extra);
    word
}

/// Asks the game for a set; keep the request until [`stop`]. `None` if the game refuses.
pub fn start(s: Source) -> Option<u16> {
    if !supported() {
        return None;
    }
    let (id, key) = key_for(s.model, s.set)?;
    let word = request(id, &key);
    (word & cmd::model_request::INDEX_MASK != 0).then_some(word)
}

pub fn ready(word: u16) -> bool {
    engine::model_request_loaded(word)
}

pub fn stop(word: u16) {
    engine::release_model_request(word);
}

// --- Cache ---------------------------------------------------------------------------------------

#[derive(Default)]
pub struct Cache {
    pub sources: Vec<Source>,
    /// Each piece, with the index of its source.
    pub pieces: BTreeMap<u32, (usize, Raw)>,
}

fn part_name(job: usize) -> String {
    format!("rescan_{:03}.txt", job / PART)
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s, 16).ok()
}

/// What collecting again has written.
fn files(g: &Game<'_>) -> Cache {
        let mut c = Cache::default();
        for part in 0..1_000 {
            let Ok(text) = g.read_mod_text(&part_name(part * PART)) else { break };
            for line in text.lines() {
                let f: Vec<&str> = line.split(' ').collect();
                match f[..] {
                    ["S", _, model, set] => {
                        if let (Ok(m), Some(set)) = (u64::from_str_radix(model, 16), hex(set)) {
                            c.sources.push(Source { model: Model::from_hash(m), set });
                        }
                    }
                    ["P", hash, kind, body, styles] | ["P", hash, kind, body, styles, _] => {
                        let look = f.get(5).map(|l| l.split(',').filter_map(hex).collect()).unwrap_or_default();
                        let (Some(hash), Some(kind)) = (hex(hash), hex(kind)) else { continue };
                        let variants: Vec<u32> = styles.split(',').filter_map(hex).collect();
                        if variants.is_empty() || c.sources.is_empty() {
                            continue;
                        }
                        let from = c.sources.len() - 1;
                        let raw = Raw { hash, name: String::new(), variants, kind, body: body == "1", look };
                        c.pieces.entry(hash).or_insert((from, raw));
                    }
                    _ => {}
                }
            }
        }
        c
}

impl Cache {
    pub fn read(g: &Game<'_>) -> Cache {
        let mut c = files(g);
        if c.built_in().is_none() {
            viper::log!("sets: the built-in collection can't be read");
        }
        c
    }

    /// Adds the collection the mod ships with. `None` if its data is cut short.
    fn built_in(&mut self) -> Option<()> {
        struct Bytes(&'static [u8]);
        impl Bytes {
            fn take(&mut self, n: usize) -> Option<u64> {
                let b = self.0.get(..n)?;
                self.0 = &self.0[n..];
                Some(b.iter().rev().fold(0, |v, &x| v << 8 | u64::from(x)))
            }
            fn u32(&mut self) -> Option<u32> {
                Some(self.take(4)? as u32)
            }
        }
        let mut b = Bytes(BUILT_IN.strip_prefix(b"NPC2")?);
        let (sources, kinds, styles, looks, pieces) = (b.u32()?, b.u32()?, b.u32()?, b.u32()?, b.u32()?);
        let width = b.u32()? as usize;
        let first = self.sources.len();
        for _ in 0..sources {
            let model = Model::from_hash(b.take(8)?);
            self.sources.push(Source { model, set: b.u32()? });
        }
        let kinds: Vec<u32> = (0..kinds).map(|_| b.u32()).collect::<Option<_>>()?;
        let styles: Vec<u32> = (0..styles).map(|_| b.u32()).collect::<Option<_>>()?;
        let looks: Vec<u32> = (0..looks).map(|_| b.u32()).collect::<Option<_>>()?;
        for _ in 0..pieces {
            let hash = b.u32()?;
            let (from, kind, body) = (b.take(2)? as usize, b.take(2)? as usize, b.take(1)? == 1);
            let n = b.take(2)?;
            let variants: Vec<u32> =
                (0..n).map(|_| styles.get(b.take(width)? as usize).copied()).collect::<Option<_>>()?;
            let n = b.take(1)?;
            let look: Vec<u32> = (0..n).map(|_| looks.get(b.take(2)? as usize).copied()).collect::<Option<_>>()?;
            let raw = Raw { hash, name: String::new(), variants, kind: *kinds.get(kind)?, body, look };
            self.pieces.entry(hash).or_insert((first + from, raw));
        }
        Some(())
    }
}

/// `Archetype* (u64 model, u32* id, u8 0)`.
const ARCHETYPE: (u32, [u8; 16]) =
    (0x000B_F810, [0x56, 0x57, 0x55, 0x53, 0x48, 0x85, 0xc9, 0x74, 0x4b, 0x44, 0x8b, 0x15, 0xb4, 0x64, 0x61, 0x07]);

/// The game's record of a model, 0 if it has none.
pub fn archetype_of(model: Model) -> usize {
    if !catalog::code_is(ARCHETYPE.0, &ARCHETYPE.1) {
        return 0;
    }
    let mut id = 0u32;
    // SAFETY: the function's first bytes were checked; it only looks the hash up.
    let f: extern "C" fn(u64, *mut u32, u8) -> usize = unsafe { core::mem::transmute(game_addr(ARCHETYPE.0)) };
    f(model.hash(), &mut id, 0)
}

/// A model's sets.
pub fn sets_of(model: Model) -> Vec<u32> {
    if !supported() {
        return Vec::new();
    }
    // SAFETY: the function's first bytes were checked; it only looks the hash up in a table.
    let f: extern "C" fn(u64) -> usize = unsafe { core::mem::transmute(game_addr(LIST_OF.0)) };
    catalog::set_list(f(model.hash())).into_iter().filter(|s| s.1 && s.0 != 0).map(|s| s.0).collect()
}

/// Dresses a ped in a loaded set.
pub fn dress(ped: ScriptHandle, s: Source) -> bool {
    let Some((_, key)) = key_for(s.model, s.set) else { return false };
    let mut a = Args::new();
    a.handle(ped)
        .u64(u64::from(key.0[0]) | u64::from(key.0[1]) << 32)
        .u64(u64::from(key.0[2]))
        .bool(false);
    // SAFETY: (Handle ped, 12-byte request id in two slots, bool) -> bool.
    unsafe { raw::call(&cmd::PED_APPLY_OUTFIT_REQUEST, &a, 1) }.bool()
}

// --- Collector -----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Start,
    Load,
    Home,
}

struct Collect {
    window: window::Shared,
    who: ScriptHandle,
    home: Vec3,
    was_invincible: bool,
    /// Round, source.
    jobs: Vec<(usize, Source)>,
    at: usize,
    phase: Phase,
    since: u64,
    began: u64,
    quiet_since: u64,
    seen: BTreeSet<u32>,
    word: u16,
    /// When the set was ready, and when a piece last came.
    ready_at: u64,
    last_new: u64,
    new: Vec<Raw>,
    part: String,
    /// Sets that loaded, sets that brought pieces, pieces.
    totals: [usize; 3],
    /// Jobs and pieces of this round.
    round: (usize, usize, usize),
    stop: bool,
    noticed: u64,
    /// The job this run began with.
    started_at: usize,
}

pub type Slot = Rc<RefCell<Option<Running>>>;

/// A collection under way.
pub struct Running(Collect);

fn say(g: &Game<'_>, msg: &str) {
    crate::say(g, msg);
}

fn write(g: &Game<'_>, name: &str, text: &str) {
    if let Err(e) = g.write_mod_file(name, text.as_bytes()) {
        viper::log!("sets: can't write {name}: {e}");
    }
}

/// Every model group's sets to load, in rounds: the first of each group, then others.
fn jobs(g: &Game<'_>) -> (Vec<(usize, Source)>, usize) {
    let mut groups: BTreeSet<u32> = BTreeSet::new();
    let mut lists: Vec<(Model, Vec<u32>)> = Vec::new();
    for m in g.ped_models() {
        let sets = sets_of(m);
        let Some(&first) = sets.first() else { continue };
        let Some((_, key)) = key_for(m, first) else { continue };
        // Models of one group share their sets.
        if groups.insert(key.0[1]) {
            lists.push((m, sets));
        }
    }
    let mut out = Vec::new();
    for round in 0..ROUNDS {
        for (m, sets) in &lists {
            let i = match round {
                0 => 0,
                1 => sets.len() - 1,
                _ => sets.len() / 2,
            };
            // The same set isn't loaded twice.
            let twice = (round == 1 && i == 0) || (round == 2 && (i == 0 || i == sets.len() - 1));
            if !twice {
                out.push((round, Source { model: *m, set: sets[i] }));
            }
        }
    }
    (out, lists.len())
}

/// Starts the collection, or asks a running one to stop.
pub fn toggle(slot: &Slot, window: &window::Shared, g: &Game<'_>) -> Result<()> {
    if let Some(r) = slot.borrow_mut().as_mut() {
        r.0.stop = true;
        viper::log!("sets: stops after this set");
        return Ok(());
    }
    if !supported() {
        say(g, "This version is not supported");
        return Ok(());
    }
    let me = g.player()?;
    if me.vehicle()?.is_some() {
        say(g, "Get out of the vehicle first");
        return Ok(());
    }
    let (jobs, groups) = jobs(g);
    viper::log!("sets: {groups} groups, {} sets to load", jobs.len());
    let mut at = 0;
    if let Ok(text) = g.read_mod_text(STATE) {
        let f: Vec<&str> = text.trim().split('|').collect();
        if let [i, n, how] = f[..] {
            if n.parse() != Ok(jobs.len()) {
                say(g, "The game's sets changed. Delete the rescan_ files to start over");
                return Ok(());
            }
            at = i.parse().unwrap_or(0);
            if how == "running" {
                viper::log!("sets: the game closed during set {at}; skipping it");
                at += 1;
            }
        }
    }
    if at >= jobs.len() {
        say(g, "All sets are collected");
        return Ok(());
    }
    let Some(list) = catalog::brief(&BTreeSet::new()) else {
        say(g, "The clothing list can't be read yet");
        return Ok(());
    };
    let now = g.now_ms();
    // Everything is counted again, also what the built-in collection has.
    let mut seen: BTreeSet<u32> = list.into_iter().map(|p| p.0).collect();
    let known = files(g).pieces;
    let already = known.len();
    seen.extend(known.keys().copied());
    let c = Collect {
        who: me.entity().handle()?,
        home: me.position()?,
        was_invincible: me.is_invincible().unwrap_or(false),
        round: (jobs[at].0, 0, 0),
        at,
        phase: Phase::Start,
        since: now,
        began: now,
        quiet_since: now,
        seen,
        word: 0,
        ready_at: 0,
        last_new: 0,
        new: Vec::new(),
        part: g.read_mod_text(&part_name(at)).unwrap_or_default(),
        totals: [0, 0, already],
        stop: false,
        noticed: 0,
        started_at: at,
        window: window.clone(),
        jobs,
    };
    let _ = me.set_invincible(true);
    let _ = g.set_traffic_density(Some(0.0));
    viper::log!("sets: collecting from set {at} of {}", c.jobs.len());
    *slot.borrow_mut() = Some(Running(c));
    let slot = slot.clone();
    g.every(150, move |g| {
        let mut s = slot.borrow_mut();
        let Some(r) = s.as_mut() else { return Ok(Flow::Stop) };
        match r.0.step(g) {
            Ok(true) => Ok(Flow::Continue),
            Ok(false) => {
                *s = None;
                Ok(Flow::Stop)
            }
            Err(e) => {
                // Loading screens and the like: try again on the next call.
                viper::log!("sets: {e}");
                Ok(Flow::Continue)
            }
        }
    });
    Ok(())
}

impl Collect {
    fn state(&self, g: &Game<'_>, how: &str) {
        write(g, STATE, &format!("{}|{}|{how}", self.at, self.jobs.len()));
    }

    fn release(&mut self) {
        if self.word != 0 {
            stop(self.word);
            self.word = 0;
        }
    }

    fn fresh(&mut self) -> Vec<Raw> {
        let new = catalog::details(&self.seen).unwrap_or_default();
        self.seen.extend(new.iter().map(|p| p.hash));
        new
    }

    /// Starts the next set that the game takes; goes home after the last.
    fn next(&mut self, g: &Game<'_>, now: u64) {
        while let Some(&(round, source)) = self.jobs.get(self.at).filter(|_| !self.stop) {
            if round != self.round.0 {
                self.round = (round, 0, 0);
            } else if round > 0 && self.round.1 >= TRIAL && self.round.2 < WORTH {
                viper::log!("sets: round {round} ends early: {} pieces from {} sets", self.round.2, self.round.1);
                while self.jobs.get(self.at).is_some_and(|j| j.0 == round) {
                    self.at += 1;
                }
                // The part file belongs to the job; the jobs left out have none.
                self.flush(g, true);
                continue;
            }
            // Written first: if the game closes now, this set is skipped the next time.
            self.state(g, "running");
            self.round.1 += 1;
            if let Some(word) = start(source) {
                self.word = word;
                (self.ready_at, self.last_new, self.since) = (0, 0, now);
                self.phase = Phase::Load;
                return;
            }
            viper::log!("sets: job {}: refused", self.at);
            self.done_with_job(g);
        }
        self.go_home(g, if self.at >= self.jobs.len() { "done" } else { "paused" });
    }

    /// Writes the results file; `fresh` starts the next one.
    fn flush(&mut self, g: &Game<'_>, fresh: bool) {
        // Every file up to this one must exist: reading stops at the first that doesn't.
        let mut name = self.at.saturating_sub(1);
        while name >= PART && g.read_mod_text(&part_name(name - PART)).is_err() {
            name -= PART;
        }
        write(g, &part_name(name), &format!("{}\n", self.part.trim_end()));
        if fresh {
            self.part.clear();
        }
    }

    fn done_with_job(&mut self, g: &Game<'_>) {
        self.at += 1;
        if self.at % PART == 0 {
            self.flush(g, true);
        } else if self.at % SAVE_EVERY == 0 {
            self.flush(g, false);
        }
    }

    /// Keeps the progress on screen.
    fn progress(&mut self, g: &Game<'_>, now: u64) {
        if now < self.noticed + 1_000 {
            return;
        }
        self.noticed = now;
        let all = self.jobs.len().max(1);
        let full = self.at * 40 / all;
        let bar: String = (0..40).map(|i| if i < full { '#' } else { '.' }).collect();
        let minutes = now.saturating_sub(self.began) as f32 / 60_000.0;
        let speed = (self.at - self.started_at) as f32 / minutes.max(0.01);
        let left = if speed > 0.5 { format!("At most {:.0} min left", (all - self.at) as f32 / speed) } else { String::from("...") };
        let lines = if self.phase == Phase::Start {
            [String::from("Waiting for a quiet moment"), String::from("This takes up to 90 s"), String::from("Then the bar starts")]
        } else {
            [
                format!("{}%  {} of {} sets", self.at * 100 / all, self.at, self.jobs.len()),
                format!("{} new pieces", self.totals[2]),
                left,
            ]
        };
        self.window.progress(g, "Rescan", &lines, &bar);
    }

    fn go_home(&mut self, g: &Game<'_>, how: &str) {
        self.release();
        self.window.hide(g);
        if !self.part.is_empty() {
            self.flush(g, false);
        }
        self.state(g, how);
        (self.phase, self.since) = (Phase::Home, g.now_ms());
        let _ = g.request_collision_at(self.home);
        say(g, &format!("Collecting {how}: {} of {} sets, {} new pieces", self.at, self.jobs.len(), self.totals[2]));
    }

    /// One call. `Ok(false)` when all is over.
    fn step(&mut self, g: &Game<'_>) -> Result<bool> {
        let now = g.now_ms();
        let me = g.player()?;
        if me.entity().handle()? != self.who {
            self.release();
            self.flush(g, false);
            self.state(g, "paused");
            let _ = g.set_traffic_density(None);
            let _ = me.set_invincible(self.was_invincible);
            self.window.hide(g);
            say(g, "Collecting paused: you are another character now");
            return Ok(false);
        }
        if self.phase == Phase::Home {
            me.teleport(self.home)?;
            if now < self.since + HOME_MS {
                return Ok(true);
            }
            let _ = me.set_invincible(self.was_invincible);
            let _ = g.set_traffic_density(None);
            say(g, "You are back");
            return Ok(false);
        }
        me.teleport(Vec3::new(self.home.x, self.home.y, self.home.z + HEIGHT))?;
        self.progress(g, now);
        match self.phase {
            Phase::Start => {
                if !self.fresh().is_empty() {
                    self.quiet_since = now;
                }
                if self.stop || now >= self.quiet_since + QUIET_MS || now >= self.began + START_MS {
                    self.next(g, now);
                }
            }
            Phase::Load => {
                let new = self.fresh();
                if !new.is_empty() {
                    self.last_new = now;
                    self.new.extend(new);
                }
                if self.ready_at == 0 && ready(self.word) {
                    self.ready_at = now;
                }
                let settled = self.ready_at != 0 && now >= self.ready_at.max(self.last_new) + SETTLE_MS;
                if !settled && now < self.since + LOAD_MS {
                    return Ok(true);
                }
                let new = core::mem::take(&mut self.new);
                let (_, source) = self.jobs[self.at];
                self.totals[0] += usize::from(self.ready_at != 0);
                if self.ready_at != 0 && !new.is_empty() {
                    self.totals[1] += 1;
                    self.totals[2] += new.len();
                    self.round.2 += new.len();
                    self.part += &format!("S {} {:016X} {:08X}\n", self.at, source.model.hash(), source.set);
                    for p in &new {
                        let styles: Vec<String> = p.variants.iter().map(|v| format!("{v:08X}")).collect();
                        let look: Vec<String> = p.look.iter().map(|l| format!("{l:08X}")).collect();
                        self.part +=
                            &format!("P {:08X} {:08X} {} {} {}\n", p.hash, p.kind, u8::from(p.body), styles.join(","), look.join(","));
                    }
                }
                self.release();
                self.done_with_job(g);
                self.next(g, now);
            }
            Phase::Home => {}
        }
        Ok(true)
    }
}
