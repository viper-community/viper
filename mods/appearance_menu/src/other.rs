//! The menu for somebody else: the character the player has focused on (the left trigger).
//!
//! The game doesn't tell mods who is focused, so this takes the one nearest to the middle of the
//! picture while the trigger is held; focusing turns the picture to that character.
//!
//! A character moves as their model does, so becoming another one needs a new character. The old
//! one is removed; one that a story needs is only made invisible, and the new one follows them.

use alloc::format;
use alloc::rc::Weak;
use alloc::vec::Vec;
use core::cell::RefCell;

use viper::appearance::Item;
use viper::controls::{self, Control};
use viper::{Error, Flow, Game, Gait, Model, Ped, Result, ScriptHandle, Vec3};

use crate::{catalog, fast, say, sets, Wardrobe};

const FOCUS: Control = Control::named("INPUT_INTERACT_LOCKON");
/// Metres, and the cosine of the widest angle from the middle of the picture.
const REACH: f32 = 15.0;
const ANGLE: f32 = 0.94;
const LOAD_MS: u64 = 12_000;
const FREE_MS: u64 = 3_000;

/// How long a model may take to load, and a dressed character before they are shown.
const MODEL_MS: u64 = 15_000;
const SHOW_MS: u64 = 500;
const WATCH_MS: u64 = 2_000;
/// The new character follows a hidden one again after this many looks (following lasts a minute).
const FOLLOW_LOOKS: u32 = 15;
/// Metres from the player at which a new character goes away.
const FAR: f32 = 200.0;
/// Metres to the side: where a new character waits until they are shown.
const SIDE: f32 = 0.8;

/// Somebody who was replaced.
pub struct Dressed {
    /// The character who can be seen.
    pub who: ScriptHandle,
    /// The first character's model and clothes, and what is worn now.
    model: Model,
    pub before: Vec<Item>,
    pub now: Vec<Item>,
    /// `who` was made here; `original` is the first character if they are still there, hidden.
    ours: bool,
    original: Option<ScriptHandle>,
    /// A new character who is being dressed, still hidden.
    next: Option<ScriptHandle>,
    job: u64,
    looks: u32,
}

fn remove(g: &Game<'_>, who: Option<ScriptHandle>) -> bool {
    who.and_then(|h| g.ped_from_handle(h)).is_some_and(|p| p.entity().delete().is_ok())
}

/// Sets the new character on their way.
fn start(g: &Game<'_>, ped: &Ped<'_>, original: Option<ScriptHandle>) {
    let r = match original.and_then(|h| g.ped_from_handle(h)) {
        Some(o) => ped.follow(&o.entity(), Vec3::new(SIDE, 0.0, 0.0), Gait::Walk, None),
        None => ped.wander(),
    };
    if let Err(e) = r {
        viper::log!("other: no task: {e}");
    }
}

fn focused<'g>(g: &'g Game<'_>) -> Result<Option<Ped<'g>>> {
    let me = g.player()?.entity().handle()?;
    let cam = g.gameplay_camera();
    let ahead = viper::camera::direction(cam.rotation);
    let mut best: Option<(f32, Ped<'g>)> = None;
    for p in g.nearby_peds(REACH)? {
        if p.entity().handle().is_ok_and(|h| h == me) {
            continue;
        }
        let Ok(at) = p.position() else { continue };
        let to = at - cam.position;
        let d = to.length();
        if d < 0.1 {
            continue;
        }
        let cos = (to.x * ahead.x + to.y * ahead.y + to.z * ahead.z) / d;
        if cos > ANGLE && best.as_ref().is_none_or(|b| cos > b.0) {
            best = Some((cos, p));
        }
    }
    Ok(best.map(|b| b.1))
}

impl Wardrobe {
    /// Whom the menu is for.
    pub fn subject<'g>(&self, g: &'g Game<'_>) -> Result<Ped<'g>> {
        match self.other {
            Some(who) => g.ped_from_handle(who).ok_or(Error::EntityGone),
            None => Ok(*g.player()?),
        }
    }

    /// Chooses whom the menu opens for: who is focused on, or else the player.
    pub fn pick(&mut self, g: &Game<'_>) -> Result<()> {
        self.other = None;
        if !controls::pressed(g, FOCUS) && !controls::pressed(g, controls::AIM) {
            return Ok(());
        }
        let Some(ped) = focused(g)? else { return Ok(()) };
        let model = ped.model()?;
        let who = ped.entity().handle()?;
        let ours = self.others.iter().any(|o| o.who == who);
        // Not children, and not animals.
        let why = if !ours && !catalog::is_adult(sets::archetype_of(model)) {
            "This works only on grown-up people"
        } else if ped.vehicle()?.is_some() {
            "They are in a vehicle"
        } else {
            viper::log!("other: model {:016X}, ambient {}", model.hash(), ped.is_ambient().unwrap_or(false));
            self.other = Some(who);
            return Ok(());
        };
        let _ = g.notify(why);
        Err(Error::Refused(why))
    }

    /// The character waits while the menu is open.
    pub fn hold_other(&mut self, g: &Game<'_>) {
        self.camera.aim(self.other);
        if let Some(ped) = self.other.and_then(|h| g.ped_from_handle(h)) {
            let _ = ped.stand_still(None);
        }
    }

    pub fn free_other(&mut self, g: &Game<'_>) {
        self.camera.aim(None);
        let Some(who) = self.other.take() else { return };
        let Some(ped) = g.ped_from_handle(who) else { return };
        // The same task again, so that it can be ended.
        if let Ok(t) = ped.stand_still(Some(1)) {
            t.cancel(g);
        }
        match self.others.iter().find(|o| o.who == who) {
            Some(o) => start(g, &ped, o.original),
            None if ped.is_ambient().unwrap_or(false) => start(g, &ped, None),
            None => {}
        }
    }

    /// The name of whom the menu is for, if it isn't the player.
    pub fn other_name(&self, g: &Game<'_>) -> Option<&'static str> {
        let m = g.ped_from_handle(self.other?)?.model().ok()?;
        Some(crate::npcs::NPCS.iter().find(|n| n.0 == m.hash()).map_or("This person", |n| n.4))
    }

    /// Replaces whom the menu is for. Without `items` the new character wears their own clothes.
    pub fn become_other(&mut self, g: &Game<'_>, model: Model, mut items: Vec<Item>) -> Result<()> {
        let Some(who) = self.other else { return Ok(()) };
        let old = self.subject(g)?.model()?;
        if old == model && items.is_empty() {
            return Ok(());
        }
        let (_, worn) = self.current(g)?;
        let before = self.before.iter().find(|b| b.0 == who).map_or(worn, |b| b.1.clone());
        self.leave_previews(g);
        let at = match self.others.iter().position(|o| o.who == who) {
            Some(i) => i,
            None => {
                self.others.push(Dressed {
                    who,
                    model: old,
                    before,
                    now: Vec::new(),
                    ours: false,
                    original: None,
                    next: None,
                    job: 0,
                    looks: 0,
                });
                self.others.len() - 1
            }
        };
        // A character still being made for an earlier choice isn't needed any more.
        self.other_job += 1;
        remove(g, self.others[at].next.take());
        self.decent_for(model, &mut items);
        self.others[at].job = self.other_job;
        self.others[at].now = items.clone();
        self.replace_other(g, self.other_job, model, items);
        Ok(())
    }

    /// Undoes a replacement.
    pub fn bring_back(&mut self, g: &Game<'_>) -> Result<()> {
        let Some(who) = self.other else { return Ok(()) };
        let Some(at) = self.others.iter().position(|o| o.who == who && o.ours) else {
            say(g, "This person was not replaced");
            return Ok(());
        };
        let o = &self.others[at];
        let (model, before, original) = (o.model, o.before.clone(), o.original);
        let Some(ped) = original.and_then(|h| g.ped_from_handle(h)) else {
            return self.become_other(g, model, before);
        };
        self.leave_previews(g);
        ped.reset_alpha()?;
        let o = self.others.remove(at);
        remove(g, o.next);
        remove(g, Some(who));
        self.other = original;
        self.hold_other(g);
        Ok(())
    }

    /// Makes a new character next to the old one, hidden until they are dressed.
    fn replace_other(&mut self, g: &Game<'_>, job: u64, model: Model, items: Vec<Item>) {
        let this = self.this.clone();
        let until = g.now_ms() + MODEL_MS;
        g.every(150, move |g| {
            let Some(this) = this.upgrade() else { return Ok(Flow::Stop) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(Flow::Continue) };
            let Some(at) = w.others.iter().position(|o| o.job == job) else { return Ok(Flow::Stop) };
            let Some(old) = g.ped_from_handle(w.others[at].who) else {
                say(g, "This person is gone");
                return Ok(Flow::Stop);
            };
            let (pos, heading) = (old.position()?, old.heading()?);
            let spot = pos + old.basis()?[0] * SIDE;
            let new = match g.spawn_ped(model, spot, heading) {
                Ok(p) => p,
                Err(Error::ModelStreaming) if g.now_ms() < until => return Ok(Flow::Continue),
                Err(e) => {
                    say(g, &format!("Can't make this character: {e}"));
                    return Ok(Flow::Stop);
                }
            };
            let _ = new.set_alpha(0);
            let _ = new.stand_still(None);
            let who = match new.entity().handle() {
                Ok(h) => h,
                Err(e) => {
                    let _ = new.entity().delete();
                    say(g, &format!("Can't make this character: {e}"));
                    return Ok(Flow::Stop);
                }
            };
            w.others[at].next = Some(who);
            if items.is_empty() {
                w.own_look(g, who, model);
            } else {
                w.dress_other(g, who, items.clone());
            }
            Ok(Flow::Stop)
        });
    }

    /// Dresses a new character in their own clothes, then shows them.
    fn own_look(&mut self, g: &Game<'_>, who: ScriptHandle, model: Model) {
        let source = sets::sets_of(model).first().map(|&set| sets::Source { model, set });
        let Some((source, word)) = source.and_then(|s| Some((s, sets::start(s)?))) else {
            self.show_other(g, who);
            return;
        };
        self.other_sets.push(word);
        let this = self.this.clone();
        g.when(LOAD_MS, move |_| sets::ready(word), move |g, ok| {
            if !ok || !sets::dress(who, source) {
                viper::log!("other: the new character's own clothes didn't load");
            }
            show_soon(g, this.clone(), who);
            Ok(())
        });
    }

    /// The new character takes the old one's place.
    fn show_other(&mut self, g: &Game<'_>, new: ScriptHandle) {
        let Some(o) = self.others.iter_mut().find(|o| o.next == Some(new)) else { return };
        o.next = None;
        let Some(ped) = g.ped_from_handle(new) else {
            say(g, "The new character is gone");
            return;
        };
        let old = o.who;
        if let Some(p) = g.ped_from_handle(old) {
            let place = p.position().and_then(|at| Ok((at, p.heading()?)));
            let gone = p.entity().delete().is_ok();
            if !gone && !o.ours {
                let _ = p.set_alpha(0);
                o.original = Some(old);
            }
            viper::log!("other: the old character {}", if gone { "was removed" } else { "is needed and was hidden" });
            if let (true, Ok((at, heading))) = (gone, place) {
                let _ = ped.teleport(at);
                let _ = ped.set_heading(heading);
            }
        }
        let _ = ped.reset_alpha();
        (o.who, o.ours, o.looks) = (new, true, 0);
        let original = o.original;
        if self.other == Some(old) {
            // The menu goes on with the new one.
            self.other = Some(new);
            self.hold_other(g);
        } else {
            start(g, &ped, original);
        }
        self.watch_others(g);
    }

    /// Keeps the new characters going, and tidies up.
    fn watch_others(&mut self, g: &Game<'_>) {
        if core::mem::replace(&mut self.other_watch, true) {
            return;
        }
        let this = self.this.clone();
        g.every(WATCH_MS, move |g| {
            let Some(this) = this.upgrade() else { return Ok(Flow::Stop) };
            let Ok(mut w) = this.try_borrow_mut() else { return Ok(Flow::Continue) };
            let Ok(me) = g.player().and_then(|p| p.position()) else { return Ok(Flow::Continue) };
            let open = w.other;
            w.others.retain_mut(|o| {
                let Some(ped) = g.ped_from_handle(o.who) else {
                    remove(g, o.next.take());
                    if let Some(p) = o.original.and_then(|h| g.ped_from_handle(h)) {
                        let _ = p.reset_alpha();
                    }
                    return false;
                };
                if !o.ours {
                    return true;
                }
                if ped.position().is_ok_and(|at| (at - me).length() > FAR) {
                    remove(g, o.next.take());
                    if let Some(p) = o.original.and_then(|h| g.ped_from_handle(h)) {
                        let _ = p.reset_alpha();
                    }
                    let _ = ped.entity().delete();
                    return false;
                }
                let Some(h) = o.original else { return true };
                o.looks += 1;
                match g.ped_from_handle(h) {
                    // The game may let go of them later.
                    Some(p) if p.entity().delete().is_err() => {
                        let _ = p.set_alpha(0);
                        if Some(o.who) != open && o.looks % FOLLOW_LOOKS == 0 {
                            start(g, &ped, o.original);
                        }
                    }
                    _ => {
                        o.original = None;
                        start(g, &ped, None);
                    }
                }
                true
            });
            Ok(Flow::Continue)
        });
    }

    /// Shows the hidden characters again and takes away those made here.
    pub fn show_originals(&self, g: &Game<'_>) {
        for o in &self.others {
            remove(g, o.next);
            if let Some(p) = o.original.and_then(|h| g.ped_from_handle(h)) {
                let _ = p.reset_alpha();
                remove(g, Some(o.who));
            }
        }
    }

    fn dress_other(&mut self, g: &Game<'_>, who: ScriptHandle, items: Vec<Item>) {
        let wait = self.hold_sets(&items);
        let hashes: Vec<u32> =
            items.iter().filter(|i| self.source_of(i.hash).is_some()).map(|i| i.hash).collect();
        let all_in = move |_: &Game<'_>| wait.iter().all(|w| sets::ready(*w)) && catalog::lists(&hashes);
        let this = self.this.clone();
        let wanted = move |w: &Wardrobe, items: &[Item]| w.others.iter().any(|o| (o.who == who || o.next == Some(who)) && o.now == items);
        g.when(LOAD_MS, all_in, move |g, loaded| {
            let Some(w) = this.upgrade() else { return Ok(()) };
            if !w.try_borrow().is_ok_and(|w| wanted(&w, &items)) {
                // Another preset was chosen meanwhile.
                return Ok(());
            }
            if !loaded {
                viper::log!("other: not every set loaded in time");
            }
            let ready = match fast::prepare(g, &items) {
                Ok(r) => r,
                Err(e) => {
                    say(g, &format!("Can't do this: {e}"));
                    give_up(g, &this, who);
                    return Ok(());
                }
            };
            let o = ready.outfit;
            g.when(LOAD_MS, move |_| fast::is_loaded(o), move |g, loaded| {
                let still = this.upgrade().is_some_and(|w| w.try_borrow().is_ok_and(|w| wanted(&w, &ready.want)));
                if still && loaded && g.ped_from_handle(who).is_some() {
                    let ok = fast::apply(o, who);
                    viper::log!("other: {} of {} pieces, {ok}", ready.items.len(), ready.want.len());
                    show_soon(g, this.clone(), who);
                } else if still {
                    say(g, "The clothes didn't load in time");
                    give_up(g, &this, who);
                }
                // The game still uses the outfit while the ped changes.
                g.after(FREE_MS, move |g| {
                    o.release(g);
                    Ok(())
                });
                Ok(())
            });
            Ok(())
        });
    }
}

/// Shows a new character once the clothes are on.
fn show_soon(g: &Game<'_>, this: Weak<RefCell<Wardrobe>>, new: ScriptHandle) {
    g.after(SHOW_MS, move |g| {
        if let Some(this) = this.upgrade() {
            if let Ok(mut w) = this.try_borrow_mut() {
                w.show_other(g, new);
            }
        }
        Ok(())
    });
}

/// Takes away a new character who couldn't be dressed.
fn give_up(g: &Game<'_>, this: &Weak<RefCell<Wardrobe>>, new: ScriptHandle) {
    let Some(this) = this.upgrade() else { return };
    let Ok(mut w) = this.try_borrow_mut() else { return };
    if let Some(o) = w.others.iter_mut().find(|o| o.next == Some(new)) {
        remove(g, o.next.take());
    }
}
