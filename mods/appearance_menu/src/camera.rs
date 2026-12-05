//! The camera of the menu and the wardrobe screen: it stands in front of the character, looks at the part being
//! changed. The character is held still, and turns with the game's own turning animation.
//!
//! Insert and Delete (or the right stick) turn the character, Home and End (or the right stick) move
//! the camera closer and farther.

use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::f32::consts::{FRAC_PI_4, PI};

use viper::controls;
use viper::{Camera, Error, Flow, Game, Key, Ped, Result, ScriptHandle, Vec3};
use viper_rt::command::{self as raw, Args};
use viper_rt::keys::{self, KeyState};
use viper_rt::layout::{Command, Site};

use crate::catalog;

/// `(Handle entity, bool)`: holds an entity where it is, or lets go of it.
const FREEZE: Command = Command {
    name: "FREEZE_ENTITY",
    hash: 0x294E_68AB_8261_0485,
    handler: Site { name: "FREEZE_ENTITY", rva: 0x03C0_8A00, bytes: &FREEZE_CODE },
    id: Site { name: "FREEZE_ENTITY_ID", rva: 0x03C0_8A4B, bytes: &[0x48, 0xb9, 0x85, 0x04, 0x61, 0x82, 0xab, 0x68, 0x4e, 0x29] },
};
const FREEZE_CODE: [u8; 16] =
    [0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0x83, 0x79, 0x10, 0x00, 0x48, 0x89, 0xce, 0x78, 0x39, 0x48];

const TICK_MS: u64 = 33;
const FOV: f32 = 45.0;
/// One press turns this far; held, again after each [`TURN_AGAIN_MS`].
const TURN_STEP: f32 = FRAC_PI_4;
const TURN_AGAIN_MS: u64 = 450;
/// The turning animation gets this long; what is left is turned without it.
const TURN_MS: u64 = 1_800;
const CLOSE: f32 = 0.08;
/// Parts of the distance per second.
const ZOOM: f32 = 1.2;
/// How long the camera gets to come on before it is asked for again.
const SHOWN_MS: u64 = 700;
const DEAD_ZONE: f32 = 0.2;
/// How fast the camera goes to a new place: the part of the way each tick.
const FOLLOW: f32 = 0.25;

/// What the camera looks at: height over the middle of the body, distance, and whether from behind.
#[derive(Clone, Copy, PartialEq)]
pub struct Focus(pub f32, pub f32, pub bool);

pub const WHOLE: Focus = Focus(0.0, 2.9, false);
/// Where each section is on the body. The first that fits wins.
const FOCUS: &[(&str, Focus)] = &[
    ("Hair / Chest hair", Focus(0.22, 1.3, false)),
    ("Hair / Body hair", Focus(0.1, 2.6, false)),
    ("Hair / Armpit hair", Focus(0.35, 1.3, false)),
    ("Hair / Leg hair", Focus(-0.45, 1.7, false)),
    ("Hair", Focus(0.66, 0.9, false)),
    ("Makeup / Body", Focus(0.1, 2.6, false)),
    ("Makeup", Focus(0.64, 0.75, false)),
    ("Body parts / Nipples", Focus(0.2, 0.75, false)),
    ("Body parts / Genitals", Focus(-0.04, 0.95, false)),
    ("Body parts / Teeth", Focus(0.6, 0.6, false)),
    ("Body parts / Eyes", Focus(0.66, 0.6, false)),
    ("Body parts / Head", Focus(0.64, 0.95, false)),
    ("Body parts / Ears", Focus(0.66, 0.8, false)),
    ("Body parts / Nails", Focus(-0.1, 1.5, false)),
    ("Body parts / Upper body", Focus(0.3, 1.6, false)),
    ("Body parts / Lower body", Focus(-0.4, 1.9, false)),
    ("Body shape / Chest", Focus(0.22, 1.2, false)),
    ("Body shape / Belly", Focus(0.12, 1.3, false)),
    ("Body shape / Butt", Focus(-0.08, 1.3, true)),
    ("Body shape / Hips", Focus(-0.05, 1.5, false)),
    ("Body shape / Back", Focus(0.3, 1.6, true)),
    ("Body shape / Thighs", Focus(-0.35, 1.5, false)),
    ("Body shape / Calves", Focus(-0.65, 1.4, false)),
    ("Body shape / Neck", Focus(0.5, 0.95, false)),
    ("Body shape / Shoulders", Focus(0.42, 1.3, false)),
    ("Body shape / Upper arms", Focus(0.28, 1.5, false)),
    ("Body shape / Forearms", Focus(0.05, 1.6, false)),
    ("Tattoos / Arms", Focus(0.2, 1.7, false)),
    ("Tattoos / Hands", Focus(-0.08, 1.3, false)),
    ("Tattoos / Legs", Focus(-0.5, 1.9, false)),
    ("Tattoos / Back", Focus(0.3, 1.5, true)),
    ("Tattoos / Torso / Butt", Focus(-0.08, 1.3, true)),
    ("Tattoos / Torso", Focus(0.25, 1.4, false)),
    ("Tattoos / Face", Focus(0.64, 0.75, false)),
    ("Tattoos / Head", Focus(0.7, 0.9, true)),
    ("Tattoos / Neck", Focus(0.52, 0.8, false)),
    ("Piercings", Focus(0.64, 0.75, false)),
    ("Headwear", Focus(0.7, 1.1, false)),
    ("Eyewear", Focus(0.66, 0.8, false)),
    ("Face wear", Focus(0.64, 0.9, false)),
    ("Jewelry / Piercings", Focus(0.64, 0.75, false)),
    ("Jewelry / Necklaces", Focus(0.42, 1.0, false)),
    ("Jewelry / Anklets", Focus(-0.85, 1.2, false)),
    ("Jewelry", Focus(0.0, 1.7, false)),
    ("Hands", Focus(-0.08, 1.4, false)),
    ("Tops", Focus(0.28, 1.8, false)),
    ("Outerwear", Focus(0.2, 2.1, false)),
    ("Bottoms", Focus(-0.4, 2.0, false)),
    ("Underwear / Socks", Focus(-0.8, 1.4, false)),
    ("Underwear", Focus(0.05, 2.2, false)),
    ("Footwear", Focus(-0.85, 1.3, false)),
    ("Bags", Focus(0.25, 1.9, true)),
    ("Belts", Focus(0.0, 1.2, false)),
];

/// What to look at for the section at `place`.
pub fn focus(place: &str) -> Focus {
    FOCUS.iter().find(|f| place == f.0 || place.strip_prefix(f.0).is_some_and(|r| r.starts_with(" / "))).map_or(WHOLE, |f| f.1)
}

#[derive(Default)]
struct State {
    on: bool,
    cam: Option<Camera>,
    focus: Option<Focus>,
    /// Where the camera is now: height, distance.
    at: Option<[f32; 2]>,
    /// The direction from the character to the camera; stays while the character turns.
    front: Option<f32>,
    /// How far the character is turned away from the camera.
    turn: f32,
    /// Until when a turn may take, and when the next one may start.
    turning: Option<u64>,
    next_turn: u64,
    zoom: f32,
    /// Whom the camera is for, if it isn't the player.
    target: Option<ScriptHandle>,
    held: Vec<ScriptHandle>,
    /// When the camera was last put on screen.
    shown: u64,
    last: u64,
    running: bool,
}

#[derive(Clone, Default)]
pub struct Shared(Rc<RefCell<State>>);

fn freeze(who: ScriptHandle, on: bool) {
    let mut a = Args::new();
    a.handle(who).bool(on);
    // SAFETY: (Handle entity, bool); inside VIper's hook, where actions and timers run. The code
    // was checked before anything was held.
    unsafe { raw::call(&FREEZE, &a, 0) };
}

impl Shared {
    /// Looks at a part of the player until [`Shared::off`].
    pub fn look(&self, g: &Game<'_>, focus: Focus) {
        let Ok(mut s) = self.0.try_borrow_mut() else { return };
        if s.focus != Some(focus) {
            s.zoom = 1.0;
            s.turn = if focus.2 { PI } else { 0.0 };
            s.focus = Some(focus);
            // Faces the camera, or shows its back.
            s.turning = None;
            s.next_turn = 0;
        }
        s.on = true;
        if s.running {
            return;
        }
        s.running = true;
        s.last = g.now_ms();
        let me = self.0.clone();
        g.every(TICK_MS, move |g| {
            let Ok(mut s) = me.try_borrow_mut() else { return Ok(Flow::Continue) };
            if !s.on {
                s.running = false;
                return Ok(Flow::Stop);
            }
            if let Err(e) = s.tick(g) {
                viper::log!("camera: {e}");
            }
            Ok(Flow::Continue)
        });
    }

    /// Whom to look at (`None`: the player).
    pub fn aim(&self, target: Option<ScriptHandle>) {
        let Ok(mut s) = self.0.try_borrow_mut() else { return };
        if s.target != target {
            s.target = target;
            (s.at, s.turning) = (None, None);
        }
    }

    pub fn off(&self, g: &Game<'_>) {
        let Ok(mut s) = self.0.try_borrow_mut() else { return };
        s.on = false;
        s.focus = None;
        (s.at, s.front, s.turning) = (None, None, None);
        s.let_go(g);
        let Some(old) = s.cam.take() else { return };
        if let Err(e) = g.stop_rendering_cameras(250) {
            viper::log!("camera: {e}");
        }
        // Let the blend back finish before the camera goes.
        g.after(400, move |_| {
            old.destroy();
            Ok(())
        });
    }
}

/// An angle between -pi and pi.
fn wrap(a: f32) -> f32 {
    viper_rt::math::wrap_angle(a)
}

fn stick(g: &Game<'_>, c: controls::Control) -> f32 {
    let v = controls::value(g, c);
    if v.abs() < DEAD_ZONE { 0.0 } else { v }
}

impl State {
    fn let_go(&mut self, g: &Game<'_>) {
        for old in self.held.drain(..) {
            if g.entity_from_handle(old).is_ok() {
                freeze(old, false);
            }
        }
    }

    fn subject<'g>(&self, g: &'g Game<'_>) -> Result<Ped<'g>> {
        match self.target {
            Some(who) => g.ped_from_handle(who).ok_or(Error::EntityGone),
            None => Ok(*g.player()?),
        }
    }

    /// Holds the player still, whoever they are now, and the character the camera is for.
    fn hold(&mut self, g: &Game<'_>) {
        if !catalog::code_is(FREEZE.handler.rva, &FREEZE_CODE) {
            return;
        }
        let Ok(me) = g.player() else { return };
        let mut want: Vec<ScriptHandle> = Vec::new();
        for p in [Some(*me), self.target.and_then(|h| g.ped_from_handle(h))].into_iter().flatten() {
            if !p.vehicle().is_ok_and(|v| v.is_some()) {
                want.extend(p.entity().handle().ok());
            }
        }
        if self.held != want {
            self.let_go(g);
            for &who in &want {
                freeze(who, true);
            }
            self.held = want;
        }
    }

    fn tick(&mut self, g: &Game<'_>) -> Result<()> {
        let now = g.now_ms();
        let dt = (now.saturating_sub(self.last) as f32 / 1000.0).min(0.2);
        self.last = now;
        let Some(Focus(height, distance, _)) = self.focus else { return Ok(()) };
        let me = self.subject(g)?;
        let (pos, heading) = (me.position()?, me.heading()?);
        let front = *self.front.get_or_insert(heading);

        let table = keys::read_game_keyboard();
        let key = |a: Key, b: Key| f32::from(u8::from(table.is_down(b))) - f32::from(u8::from(table.is_down(a)));
        let around = (key(Key::Insert, Key::Delete) + stick(g, controls::LOOK_LR)).clamp(-1.0, 1.0);
        let nearer = (key(Key::Home, Key::End) + stick(g, controls::LOOK_UD)).clamp(-1.0, 1.0);
        self.zoom = (self.zoom * (1.0 + nearer * ZOOM * dt)).clamp(0.45, 2.5);
        if around.abs() > 0.5 && now >= self.next_turn {
            self.turn = wrap(self.turn + TURN_STEP * around.signum());
            self.next_turn = now + TURN_AGAIN_MS;
            self.turning = None;
        }
        let want = wrap(front + self.turn);
        let off = wrap(want - heading).abs();
        match self.turning {
            None if off > CLOSE && me.vehicle().is_ok_and(|v| v.is_none()) => {
                // A held character doesn't turn.
                self.let_go(g);
                let started = me.turn_to(want, Some(TURN_MS as u32));
                if let Err(e) = started {
                    viper::log!("camera: can't turn: {e}");
                    me.set_heading(want)?;
                }
                self.turning = Some(now + TURN_MS);
            }
            None => self.hold(g),
            Some(until) if off <= CLOSE || now >= until => {
                if off > CLOSE {
                    me.set_heading(want)?;
                }
                self.turning = None;
                if self.target.is_some() {
                    // The turn took the place of waiting.
                    let _ = me.stand_still(None);
                }
                self.hold(g);
            }
            Some(_) => {
                // Walking would end the turn.
                for c in [controls::MOVE_LR, controls::MOVE_UD] {
                    controls::disable(g, c);
                }
            }
        }

        let goal = [height, distance * self.zoom];
        let at = match self.at {
            None => goal,
            Some(a) => core::array::from_fn(|i| a[i] + (goal[i] - a[i]) * FOLLOW),
        };
        self.at = Some(at);
        let ahead = viper_rt::math::forward(front);
        // The character stands right of the middle: the list is on the left.
        let aside = Vec3::new(ahead.y, -ahead.x, 0.0) * (at[1] * 0.16);
        let target = Vec3::new(pos.x, pos.y, pos.z + at[0]) + aside;
        let from = target + ahead * at[1] + Vec3::new(0.0, 0.0, at[1] * 0.05);

        let cam = match self.cam {
            Some(c) => c,
            None => {
                if g.cameras_rendering() {
                    // A scene of the game, or our own camera going away: later.
                    return Ok(());
                }
                let view = g.gameplay_camera();
                let c = g.create_camera(from, view.rotation, FOV)?;
                c.look_at(from, target)?;
                if let Err(e) = g.render_cameras(&c, 250) {
                    c.destroy();
                    return Err(e);
                }
                viper::log!("camera: on");
                self.shown = now;
                self.cam = Some(c);
                c
            }
        };
        if cam.look_at(from, target).is_err() {
            // The game took the camera away (a cutscene, a loading screen).
            viper::log!("camera: gone");
            self.cam = None;
        } else if now > self.shown + SHOWN_MS && !g.cameras_rendering() {
            // The game went back to its own camera by itself.
            viper::log!("camera: the game switched it off; on again");
            self.shown = now;
            g.render_cameras(&cam, 0)?;
        }
        Ok(())
    }
}
