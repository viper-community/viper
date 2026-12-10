//! A trainer, as an example VIper mod.
//!
//! **F4** opens the trainer menu: *Spawn vehicle* (every vehicle the game has, by name, with a
//! search field: type to filter, Enter to spawn), *Characters & Warp*, *Player* (heal, invincible,
//! infinite ammo, infinite stamina, fast run, bullet/fire/explosion proofs, no fall damage, no
//! ragdoll, and *Character*), *Vehicle* (repair, flip upright, boost, invincible vehicle, engine
//! on/off, more power), *Weapons* (every weapon you can carry, by name), and *World* (teleport to
//! the map waypoint, time of day, freeze time, weather, slow motion, clear the area). Each action
//! shows a short message on screen. Arrows or the numpad move, Enter selects, Backspace or Escape
//! goes back.
//!
//! | Action            | Default   | What it does                                                         |
//! |-------------------|-----------|----------------------------------------------------------------------|
//! | `spawn_vehicle`   | F5        | Spawns a vehicle 5 m ahead of the player and seats them in it.¹      |
//! | `give_weapons`    | F6        | Gives the configured weapons with ammo and draws the first.          |
//! | `clear_wanted`    | F7        | Clears the wanted level.                                             |
//! | `never_wanted`    | F8        | Toggles "never wanted" (no wanted level, police ignore your crimes). |
//! | `invincible`      | F9        | Toggles invincibility (the player takes no damage).                  |
//! | `spawn_companion` | F10       | Spawns a ped 3 m ahead of the player, facing them.                   |
//! | `spawn_prop`      | F11       | Puts a prop on the ground 2 m ahead of the player.                   |
//! | `inspect`         | F12       | Entity inspector: logs the nearest people, vehicles and objects.     |
//! | `look`            | Shift+F12 | "What am I looking at": what lies straight ahead, shown on screen.   |
//!
//! ¹ Once it has settled (about 1.5 s). With `enter_spawned = false` (or *Vehicle → Get in spawned
//! vehicles* off) the vehicle is only placed; in a vehicle already, it is placed 7 m ahead.
//!
//! Settings (`[mod]` in viper.toml):
//! * `vehicle`: the vehicle to spawn, by the name the game shows (`"Banshee"`, `"Bravado Banshee"`;
//!   the best search match is used) or by 64-bit model hash. Default: the model of the nearest
//!   vehicle, or the first vehicle-cheat model this build knows when no vehicle is near.
//! * `companion` / `prop`: the ped and object models `spawn_companion` and `spawn_prop` use (64-bit
//!   model hashes). Default: the model of the nearest ped (or the player's own) and of the nearest
//!   prop. A model that isn't in memory is requested; the spawn happens once it is.
//! * `enter_spawned`: seat the player in a vehicle they spawn (default `true`).
//! * `weapons`: comma-separated weapons, by name or by 32-bit hash (`0x63701876`); `ammo` (default
//!   250). No default: GTA VI's weapon names differ from earlier games'.
//!
//! A vehicle model that isn't in memory is requested first; the vehicle appears once it has loaded
//! (within `viper.model_wait_ms`).

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

use viper::menu::{self, Event, Menu, MenuHandler, Page, Row};
use viper::{
    catalog, vehicle, CriminalStatus, DamageType, Entity, Error, Flow, Game, Key, Mod, Model,
    RelationshipLevel, Result, TaskId, VehicleModel, Weapon, WeaponModel,
};

/// How far ahead of the player the vehicle appears.
const SPAWN_DISTANCE_M: f32 = 5.0;
/// How far ahead it appears when the player is in a vehicle already (clear of its nose).
const SPAWN_DISTANCE_DRIVING_M: f32 = 7.0;
/// Whether a spawned vehicle is entered (`[mod] enter_spawned`, *Get in spawned vehicles*).
static ENTER_SPAWNED: AtomicBool = AtomicBool::new(true);
/// How far around the player `inspect` looks, and how many of each kind it lists.
const INSPECT_RADIUS_M: f32 = 50.0;
const INSPECT_EACH: usize = 5;
/// Where companions and props appear, ahead of the player.
const COMPANION_DISTANCE_M: f32 = 3.0;
const PROP_DISTANCE_M: f32 = 2.0;
/// How far to look for a vehicle to copy when no model is configured.
const COPY_RADIUS_M: f32 = 80.0;

viper::register!(register);

fn register(m: &mut Mod) {
    let configured: Option<Choice> = m.setting("vehicle").map(|v| {
        let v = v.trim();
        let hash = match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
            Some(hex) => u64::from_str_radix(&hex.replace('_', ""), 16).ok(),
            None => v.parse::<u64>().ok(),
        };
        match hash {
            Some(h) => Choice::Hash(Model::from_hash(h)),
            None => Choice::Name(v.into()),
        }
    });
    let weapons: Vec<Weapon> = match m.setting("weapons") {
        Some(list) => list
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|w| match w.strip_prefix("0x").map(|h| u32::from_str_radix(&h.replace('_', ""), 16)) {
                Some(Ok(hash)) => Weapon::from_hash(hash),
                _ => Weapon::from_name(w),
            })
            .collect(),
        None => Vec::new(),
    };
    let ammo = m.setting_u64("ammo").map_or(250, |a| a.min(9999) as u32);

    ENTER_SPAWNED.store(m.setting_bool("enter_spawned").unwrap_or(true), Ordering::Relaxed);
    m.action("spawn_vehicle", Key::F5, move |g| {
        let model = match &configured {
            Some(Choice::Hash(m)) => *m,
            Some(Choice::Name(name)) => match g.find_vehicle_models(name).first() {
                Some(v) => v.model,
                None => return Err(Error::NotFound),
            },
            None => nearest_vehicle_model(g)?,
        };
        spawn(g, model)
    });

    m.menu(Key::F4, TrainerMenu::default());

    let companion = m.setting("companion").and_then(parse_hash);
    m.action("spawn_companion", Key::F10, move |g| {
        let me = g.player()?;
        let at = me.ahead(COMPANION_DISTANCE_M)?;
        let model = match companion {
            Some(m) => m,
            None => match g.peds_near(at, COPY_RADIUS_M).first() {
                Some(p) => p.model()?,
                None => me.model()?,
            },
        };
        // Facing the player.
        g.spawn_ped(model, at, me.heading()? + core::f32::consts::PI)?;
        g.notify("Companion spawned")
    });

    let prop = m.setting("prop").and_then(parse_hash);
    m.action("spawn_prop", Key::F11, move |g| {
        let me = g.player()?;
        let at = me.ahead(PROP_DISTANCE_M)?;
        let model = match prop {
            Some(m) => m,
            None => {
                let near = g.objects_near(at, COPY_RADIUS_M);
                near.iter().find_map(|o| o.model().ok().filter(|m| m.hash() != 0)).ok_or(Error::NotFound)?
            }
        };
        g.spawn_object_on_ground(model, at, me.heading()?)?;
        g.notify("Prop placed")
    });

    m.action("give_weapons", Key::F6, move |g| {
        if weapons.is_empty() {
            return Err(Error::InvalidArgument("no weapons configured: set `weapons` in viper.toml"));
        }
        let me = g.player()?;
        // The last weapon given is the one drawn, so give the first one last.
        for w in weapons.iter().rev() {
            me.give_weapon(*w, ammo)?;
        }
        Ok(())
    });

    m.action("clear_wanted", Key::F7, |g| g.player()?.clear_wanted_level());

    m.action("invincible", Key::F9, |g| {
        let me = g.player()?;
        let on = !me.is_invincible()?;
        me.set_invincible(on)?;
        viper::log!("invincible: {}", if on { "on" } else { "off" });
        Ok(())
    });

    let mut never_wanted = false;
    m.action("never_wanted", Key::F8, move |g| {
        g.player()?.never_wanted(!never_wanted)?;
        never_wanted = !never_wanted;
        viper::log!("never wanted: {}", if never_wanted { "on" } else { "off" });
        Ok(())
    });

    m.action("inspect", Key::F12, inspect);
    m.action("look", viper::Chord::new(Key::F12).shift(), look);
}

/// "What am I looking at": what lies straight ahead of the player, up to 60 m, shown on screen.
fn look(g: &Game<'_>) -> Result<()> {
    let me = g.player()?;
    let eye = me.position()? + viper::Vec3::new(0.0, 0.0, 0.6);
    let ahead = me.ahead(60.0)? + viper::Vec3::new(0.0, 0.0, 0.6);
    let text = match g.raycast(eye, ahead, viper::query::Hits::EVERYTHING, Some(&me.entity()))? {
        None => alloc::string::String::from("Nothing ahead"),
        Some(hit) => {
            let d = hit.position.distance(eye);
            match hit.entity {
                Some(e) => alloc::format!("{:?} {} at {d:.1} m", e.kind(), e.model()?),
                None => alloc::format!("The world (ground or a building) at {d:.1} m"),
            }
        }
    };
    viper::log!("look: {text}");
    g.notify(&text)
}

/// Logs what is around the player: pool use, and the nearest people, vehicles and objects with
/// their model, distance, speed and health. Shows the nearest vehicle on screen.
fn inspect(g: &Game<'_>) -> Result<()> {
    for s in g.pool_stats() {
        viper::log!("inspect: {:?} pool {}/{}", s.kind, s.count, s.capacity);
    }
    let here = g.player()?.position()?;
    let line = |e: &Entity<'_>| -> Result<alloc::string::String> {
        let (hp, max) = e.health().unwrap_or((0.0, 0.0));
        Ok(alloc::format!(
            "{:?} {} at {:.1} m, {:.1} m/s, health {hp:.0}/{max:.0}",
            e.kind(),
            e.model()?,
            e.position()?.distance(here),
            e.speed().unwrap_or(0.0),
        ))
    };
    for p in g.nearby_peds(INSPECT_RADIUS_M)?.iter().take(INSPECT_EACH) {
        viper::log!("inspect: {}", line(p)?);
    }
    for v in g.nearby_vehicles(INSPECT_RADIUS_M)?.iter().take(INSPECT_EACH) {
        viper::log!("inspect: {}", line(v)?);
    }
    for o in g.nearby_objects(INSPECT_RADIUS_M)?.iter().take(INSPECT_EACH) {
        viper::log!("inspect: {}{}", line(o)?, if o.is_pickup()? { " (pickup)" } else { "" });
    }
    match g.closest_vehicle(INSPECT_RADIUS_M) {
        Ok(v) => g.notify(&line(&v)?),
        Err(Error::NotFound) => g.notify("No vehicle nearby"),
        Err(e) => Err(e),
    }
}

/// Spawns `model` ahead of the player and, with *Get in spawned vehicles* on and the player on
/// foot, seats them in it. A model that isn't in memory yet makes `spawn_vehicle` request it and
/// return `ModelStreaming`, which makes VIper run the action (or timer step) again until the model
/// is in.
///
/// `enter` doesn't seat at once: VIper waits until the new vehicle has settled in the world, as
/// seating it on the frame it appears can leave the player unable to move (issue #7).
fn spawn(g: &Game<'_>, model: Model) -> Result<()> {
    let me = g.player()?;
    let driving = me.vehicle()?.is_some();
    let distance = if driving { SPAWN_DISTANCE_DRIVING_M } else { SPAWN_DISTANCE_M };
    let car = g.spawn_vehicle(model, me.ahead(distance)?, me.heading()?)?;
    if driving || !ENTER_SPAWNED.load(Ordering::Relaxed) {
        say(g, "Vehicle spawned ahead of you");
        return Ok(());
    }
    me.enter(&car)
}

// Menu pages, and the rows of the fixed pages.
const MAIN: u32 = 0;
const SPAWN: u32 = 1;
const PLAYER: u32 = 2;
const VEHICLE: u32 = 3;
const WEAPONS: u32 = 4;
const WORLD: u32 = 5;
const WEATHER: u32 = 6;
const MAIN_SPAWN: usize = 0;
const MAIN_CHARACTERS: usize = 1;
const MAIN_PLAYER: usize = 2;
const MAIN_VEHICLE: usize = 3;
const MAIN_WEAPONS: usize = 4;
const MAIN_WORLD: usize = 5;
const WORLD_TELEPORT: usize = 0;
/// World rows 1..=4: these times of day.
const TIMES: [(&str, u32); 4] = [("Morning", 8), ("Noon", 12), ("Evening", 19), ("Night", 0)];
const WORLD_FREEZE: usize = 5;
const WORLD_WEATHER: usize = 6;
const WORLD_SLOW: usize = 7;
const WORLD_CLEAR: usize = 8;
const WORLD_SKIP_MISSION: usize = 9;
const WORLD_SKIP_CHECKPOINT: usize = 10;
const WORLD_SKIP_CUTSCENE: usize = 11;
/// The slow-motion scale.
const SLOW: f32 = 0.3;
/// The radius "Clear area" clears, in metres.
const CLEAR_RADIUS: f32 = 60.0;
/// Rounds given with a weapon from the menu.
const MENU_AMMO: u32 = 250;
const VEHICLE_REPAIR: usize = 0;
const VEHICLE_FLIP: usize = 1;
const VEHICLE_BOOST: usize = 2;
const VEHICLE_INVINCIBLE: usize = 3;
const VEHICLE_ENGINE: usize = 4;
const VEHICLE_POWER: usize = 5;
const VEHICLE_ENTER_SPAWNED: usize = 6;
/// The power change "More power" applies, in percent.
const POWER_PERCENT: f32 = 50.0;
/// The speed "Boost" sends the vehicle forward at, in m/s (about 180 km/h).
const BOOST_SPEED: f32 = 50.0;
const PLAYER_HEAL: usize = 0;
const PLAYER_INVINCIBLE: usize = 1;
const PLAYER_AMMO: usize = 2;
const PLAYER_STAMINA: usize = 3;
const PLAYER_RUN: usize = 4;
const PLAYER_BULLET: usize = 5;
const PLAYER_FIRE: usize = 6;
const PLAYER_EXPLOSION: usize = 7;
const PLAYER_FALL: usize = 8;
const PLAYER_RAGDOLL: usize = 9;
const PLAYER_CHARACTER: usize = 10;
const PLAYER_RELATIONSHIP: usize = 11;
const PLAYER_CRIMINAL: usize = 12;
const CHARACTER: u32 = 7;
const RELATIONSHIP: u32 = 8;
const CRIMINAL: u32 = 9;
const WARP_PEDS: u32 = 10;
const CONTROL_PEDS: u32 = 11;
/// Radius searched for other characters to warp to or take control of.
const CHAR_SEARCH_RADIUS: f32 = 500.0;
const CHAR_LIST_LIMIT: usize = 25;
/// Characters for the Character page: the name shown and the ped model.
const CHARACTERS: [(&str, Model); 3] = [
    ("Jason", Model::from_hash(0xFBF1_DAE4_1545_B75D)),
    ("Lucia", Model::from_hash(0x6B13_B6B4_3F95_9856)),
    ("Mandy", Model::from_hash(0x9546_0BFD_B390_7738)),
];

fn character_label(model: Model) -> Option<&'static str> {
    CHARACTERS.iter().find(|&&(_, m)| m == model).map(|&(name, _)| name)
}
/// The sprint multiplier of "Fast run".
const FAST_RUN: f32 = 1.5;

/// The trainer menu: a vehicle picker and the player's abilities.
#[derive(Default)]
struct TrainerMenu {
    /// Every vehicle model, read when the picker first opens.
    vehicles: Vec<VehicleModel>,
    /// The models on the picker page, in row order.
    listed: Vec<Model>,
    /// The weapons on the weapons page, in row order.
    weapons: Vec<Weapon>,
    /// The weather types on the weather page after "Natural", in row order.
    weathers: Vec<u32>,
    /// Whether "Skip checkpoint on fail" is enabled.
    skip_checkpoint: bool,
    /// Periodic re-apply task while `skip_checkpoint` is enabled (mission scripts reload on retry).
    skip_task: Option<TaskId>,
    /// Fixed Jason & Lucia relationship level, if pinned.
    fixed_relationship: Option<RelationshipLevel>,
    /// Periodic re-apply task while `fixed_relationship` is set.
    relationship_task: Option<TaskId>,
    /// Fixed criminal profile (temperament) level, if pinned.
    fixed_criminal: Option<CriminalStatus>,
    /// Periodic re-apply task while `fixed_criminal` is set.
    criminal_task: Option<TaskId>,
    /// Addresses of other characters listed on `WARP_PEDS` / `CONTROL_PEDS`.
    listed_peds: Vec<usize>,
    /// Original player ped address saved before `switch_player_to` (nearby takeover).
    saved_player_ped: Option<usize>,
}

/// Logs `msg` and shows it on screen.
fn say(g: &Game<'_>, msg: &str) {
    viper::log!("{msg}");
    let _ = g.notify(msg);
}

impl TrainerMenu {
    /// Fills the picker with the vehicles matching `query`.
    fn list(&mut self, query: &str) -> Vec<Row> {
        let found = catalog::search(&self.vehicles, query);
        self.listed = found.iter().map(|v| v.model).collect();
        found
            .into_iter()
            .map(|v| {
                // Names in a script the menu's font lacks (the game in Chinese, say) would show as
                // boxes: show the model hash instead (the search finds it by its first digits).
                let make = if menu::drawable(&v.make) { v.make.clone() } else { String::new() };
                let name = if v.name.is_empty() {
                    v.label()
                } else if menu::drawable(&v.name) {
                    v.name.clone()
                } else {
                    alloc::format!("{:#018x}", v.model.hash())
                };
                Row::action(name).detail(make)
            })
            .collect()
    }

    /// The player page, showing what is on now.
    fn player_page(&self, g: &Game<'_>) -> Result<Page> {
        let me = g.player()?;
        let rel_desc = match self.fixed_relationship {
            Some(lvl) => alloc::format!("Fixed at {}.", lvl.label()),
            None => alloc::string::String::from("Fix Jason & Lucia's relationship level (1-4)."),
        };
        let crim_desc = match self.fixed_criminal {
            Some(st) => alloc::format!("Fixed at {}.", st.label()),
            None => alloc::string::String::from("Fix Jason & Lucia's criminal profile (1-4)."),
        };
        Ok(Page::new(
            PLAYER,
            "Player",
            alloc::vec![
                Row::action("Heal").description("Full health; gets you up if you're down."),
                Row::toggle("Invincible", me.is_invincible()?).description("You take no damage from anything."),
                Row::toggle("Infinite ammo", me.has_infinite_ammo()).description("No reloading, and ammo never runs out."),
                Row::toggle("Infinite stamina", me.has_infinite_stamina()?).description("Sprint and swim without tiring."),
                Row::toggle("Fast run", me.run_speed() > 1.0).description("Sprint half again as fast."),
                Row::toggle("Bulletproof", me.is_proof(DamageType::BULLET)?).description("Guns don't hurt you."),
                Row::toggle("Fireproof", me.is_proof(DamageType::FIRE)?).description("Fire doesn't hurt you."),
                Row::toggle("Explosion-proof", me.is_proof(DamageType::EXPLOSION)?).description("Explosions don't hurt you."),
                Row::toggle("No fall damage", me.is_proof(DamageType::FALL)?).description("Falls don't hurt you."),
                Row::toggle("No ragdoll", !me.can_ragdoll()?).description("You stay on your feet when hit."),
                Row::submenu("Character").description(if g.player_model_changed() { "Playing as someone else." } else { "Play as another character." }),
                Row::submenu("Relationship status").description(rel_desc),
                Row::submenu("Criminal status").description(crim_desc),
            ],
        ))
    }

    fn character_page(&self) -> Page {
        let mut rows: Vec<Row> = CHARACTERS
            .iter()
            .map(|&(name, _)| Row::action(alloc::format!("Play as {name}")).description("Swap into this character model."))
            .collect();
        rows.push(Row::action("Back to yourself").description("Return to your original character."));
        rows.push(Row::submenu("Warp to other character").description("Teleport next to any nearby character (Jason, Lucia, NPCs)."));
        rows.push(Row::submenu("Control nearby character").description("Take direct control of any nearby character."));
        Page::new(CHARACTER, "Characters & Warp", rows)
    }

    fn nearby_characters_page(&mut self, g: &Game<'_>, page_id: u32, title: &str) -> Result<Page> {
        let me = g.player()?;
        let here = me.position()?;
        let my_addr = me.entity().address();
        let mut candidates: Vec<(bool, f32, usize, String, String)> = Vec::new();
        for p in g.peds() {
            let addr = p.entity().address();
            if addr == my_addr {
                continue;
            }
            let Ok(pos) = p.position() else { continue };
            let dist = pos.distance(here);
            let model = p.model().unwrap_or(Model::from_hash(0));
            let known = character_label(model);
            if known.is_none() && dist > CHAR_SEARCH_RADIUS {
                continue;
            }
            let label = match known {
                Some(name) => alloc::format!("{name} (story)"),
                None => alloc::format!("Ped {model}"),
            };
            let detail = alloc::format!("{dist:.0} m");
            candidates.push((known.is_some(), dist, addr, label, detail));
        }
        // Story characters (Jason/Lucia/Mandy) first, then closest NPCs.
        candidates.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal))
        });
        candidates.truncate(CHAR_LIST_LIMIT);
        self.listed_peds = candidates.iter().map(|c| c.2).collect();
        let rows = if candidates.is_empty() {
            alloc::vec![Row::action("No other characters loaded nearby")]
        } else {
            candidates
                .into_iter()
                .map(|(_, _, _, label, detail)| Row::action(label).detail(detail))
                .collect()
        };
        Ok(Page::new(page_id, title, rows))
    }

    fn relationship_rows(&self) -> Vec<Row> {
        let mut rows = alloc::vec![
            Row::action("Natural")
                .detail(if self.fixed_relationship.is_none() { "active" } else { "" })
                .description("Relationship changes naturally."),
        ];
        for level in RelationshipLevel::ALL {
            rows.push(
                Row::action(level.label())
                    .detail(if self.fixed_relationship == Some(level) { "fixed" } else { "" }),
            );
        }
        rows
    }

    fn criminal_rows(&self) -> Vec<Row> {
        let mut rows = alloc::vec![
            Row::action("Natural")
                .detail(if self.fixed_criminal.is_none() { "active" } else { "" })
                .description("Criminal profile changes naturally."),
        ];
        for status in CriminalStatus::ALL {
            rows.push(
                Row::action(status.label())
                    .detail(if self.fixed_criminal == Some(status) { "fixed" } else { "" }),
            );
        }
        rows
    }

}

/// Runs `f` on the vehicle the player is in.
fn with_vehicle<T>(g: &Game<'_>, f: impl FnOnce(&viper::Vehicle<'_>) -> Result<T>) -> Result<T> {
    let me = g.player()?;
    let v = me.vehicle()?.ok_or(Error::Refused("you're not in a vehicle"))?;
    f(&v)
}

impl TrainerMenu {
    /// The vehicle page, showing what is on now.
    fn vehicle_page(g: &Game<'_>) -> Page {
        let invincible = with_vehicle(g, |v| v.is_invincible()).unwrap_or(false);
        let engine = with_vehicle(g, |v| v.is_engine_on()).unwrap_or(false);
        let power = with_vehicle(g, |v| v.power_percent()).unwrap_or(0.0) > 0.0;
        Page::new(
            VEHICLE,
            "Vehicle",
            alloc::vec![
                Row::action("Repair & clean").description("Fixes the vehicle you're in."),
                Row::action("Flip upright").description("Puts it back on its wheels."),
                Row::action("Boost").description("Shoots it forward."),
                Row::toggle("Invincible vehicle", invincible).description("The vehicle you're in takes no damage."),
                Row::toggle("Engine", engine).description("Starts or stops the engine; a stopped engine stays off."),
                Row::toggle("More power", power).description("Half again the top speed and pull."),
                Row::toggle("Get in spawned vehicles", ENTER_SPAWNED.load(Ordering::Relaxed))
                    .description("Seats you in a vehicle you spawn on foot, once it has settled."),
            ],
        )
    }
}

impl TrainerMenu {
    /// The world page, showing what is on now.
    fn world_page(&self, g: &Game<'_>) -> Page {
        let (h, m) = g.clock();
        let mut rows = alloc::vec![Row::action("Teleport to waypoint").description("Takes you to the waypoint on your map.")];
        for (name, hour) in TIMES {
            rows.push(Row::action(name).detail(alloc::format!("{hour}:00")));
        }
        rows.push(Row::toggle("Freeze time", g.is_clock_frozen()).description(alloc::format!("Now {h}:{m:02}.")));
        rows.push(Row::submenu("Weather"));
        rows.push(Row::toggle("Slow motion", g.slow_motion().is_some()));
        rows.push(Row::action("Clear area").description("Removes the traffic and people around you."));
        rows.push(Row::action("Skip mission").description("Passes and skips the current story mission."));
        rows.push(
            Row::toggle("Skip checkpoint on fail", self.skip_checkpoint)
                .description("Always show Skip Checkpoint (X) on the mission fail screen."),
        );
        rows.push(Row::action("Skip cutscene").description("Skips the current cutscene."));
        Page::new(WORLD, "World", rows)
    }
}

impl MenuHandler for TrainerMenu {
    fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
        Ok(Page::new(
            MAIN,
            "VIper",
            alloc::vec![
                Row::submenu("Spawn vehicle").description("Pick any car/vehicle to spawn next to you (search supported)."),
                Row::submenu("Characters & Warp").description("Play as Jason/Lucia/Mandy, warp to or control other characters."),
                Row::submenu("Player").description("Health, invincibility, ammo, stamina, speed, proofs, character."),
                Row::submenu("Vehicle").description("Repair, flip, boost, invincibility, more power."),
                Row::submenu("Weapons").description("Pick a weapon to carry."),
                Row::submenu("World").description("Waypoint teleport, time, weather, slow motion."),
            ],
        ))
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        let on_off = |on: bool| if on { "on" } else { "off" };
        match event {
            Event::Selected { page: MAIN, row: MAIN_SPAWN } => {
                if self.vehicles.is_empty() {
                    self.vehicles = g.vehicle_models();
                }
                let rows = self.list("");
                menu.push(Page::new(SPAWN, "Spawn vehicle", rows).with_search());
            }
            Event::Selected { page: MAIN, row: MAIN_CHARACTERS } => menu.push(self.character_page()),
            Event::Selected { page: MAIN, row: MAIN_PLAYER } => menu.push(self.player_page(g)?),
            Event::Selected { page: MAIN, row: MAIN_VEHICLE } => menu.push(Self::vehicle_page(g)),
            Event::Selected { page: MAIN, row: MAIN_WEAPONS } => {
                let me = g.player()?;
                let available: Vec<WeaponModel> = g
                    .weapons()
                    .into_iter()
                    .filter(|w| me.can_take_weapon(w.weapon).unwrap_or(false) || me.has_weapon(w.weapon).unwrap_or(false))
                    .collect();
                self.weapons = available.iter().map(|w| w.weapon).collect();
                let rows = available
                    .iter()
                    .map(|w| {
                        let label = w.label();
                        let label = if menu::drawable(&label) { label } else { alloc::format!("{:#010x}", w.weapon.hash()) };
                        Row::action(label).detail(w.group.clone())
                    })
                    .collect();
                menu.push(Page::new(WEAPONS, "Weapons", rows));
            }
            Event::Selected { page: MAIN, row: MAIN_WORLD } => menu.push(self.world_page(g)),
            Event::Selected { page: WORLD, row: WORLD_TELEPORT } => {
                g.player()?.teleport_to_waypoint()?;
                say(g, "Teleporting to the waypoint");
            }
            Event::Selected { page: WORLD, row } if (1..=TIMES.len()).contains(&row) => {
                let (name, hour) = TIMES[row - 1];
                g.set_clock(hour, 0)?;
                say(g, &alloc::format!("{name} ({hour}:00)"));
            }
            Event::Toggled { page: WORLD, row: WORLD_FREEZE, on } => {
                g.freeze_clock(on);
                say(g, &alloc::format!("Freeze time: {}", on_off(on)));
            }
            Event::Toggled { page: WORLD, row: WORLD_SLOW, on } => {
                g.set_slow_motion(on.then_some(SLOW))?;
                say(g, &alloc::format!("Slow motion: {}", on_off(on)));
            }
            Event::Selected { page: WORLD, row: WORLD_CLEAR } => {
                let (vehicles, people) = g.clear_area(CLEAR_RADIUS)?;
                say(g, &alloc::format!("Cleared {vehicles} vehicles and {people} people"));
            }
            Event::Selected { page: WORLD, row: WORLD_SKIP_MISSION } => {
                if g.skip_mission()? {
                    say(g, "Skipping mission...");
                } else {
                    say(g, "No active mission to skip");
                }
            }
            Event::Toggled { page: WORLD, row: WORLD_SKIP_CHECKPOINT, on } => {
                if let Some(id) = self.skip_task.take() {
                    g.cancel(id);
                }
                let applied = g.set_always_offer_skip_checkpoint(on)?;
                self.skip_checkpoint = on;
                if on {
                    self.skip_task = Some(g.every(2000, |g| {
                        let _ = g.set_always_offer_skip_checkpoint(true);
                        Ok(Flow::Continue)
                    }));
                    if applied {
                        say(g, "Skip checkpoint on fail: on");
                    } else {
                        say(g, "Skip checkpoint on fail: on (waiting for mission)");
                    }
                } else {
                    say(g, "Skip checkpoint on fail: off");
                }
            }
            Event::Selected { page: WORLD, row: WORLD_SKIP_CUTSCENE } => {
                if g.skip_cutscene()? {
                    say(g, "Skipped cutscene");
                } else {
                    say(g, "No skippable cutscene");
                }
            }
            Event::Selected { page: WORLD, row: WORLD_WEATHER } => {
                // The named types: the rest are the game's regional and scripted variants.
                let types: alloc::vec::Vec<_> = g.weather_types().into_iter().filter(|&(_, name)| !name.is_empty()).collect();
                let held = g.held_weather();
                self.weathers = types.iter().map(|&(h, _)| h).collect();
                let mut rows = alloc::vec![Row::action("Natural").description("The weather changes by itself.")];
                rows.extend(types.iter().map(|&(h, name)| {
                    let label = if name.is_empty() { alloc::format!("{h:#010x}") } else { name.into() };
                    Row::action(label).detail(if held == Some(h) { "current" } else { "" })
                }));
                menu.push(Page::new(WEATHER, "Weather", rows));
            }
            Event::Selected { page: WEATHER, row: 0 } => {
                g.clear_weather();
                say(g, "Weather: natural");
            }
            Event::Selected { page: WEATHER, row } => {
                if let Some(&h) = self.weathers.get(row - 1) {
                    g.set_weather(h)?;
                    let name = menu.page().and_then(|p| p.rows.get(row)).map(|r| r.label.clone()).unwrap_or_default();
                    say(g, &alloc::format!("Weather: {name}"));
                }
            }
            Event::Selected { page: WEAPONS, row } => {
                if let Some(&w) = self.weapons.get(row) {
                    g.player()?.give_weapon(w, MENU_AMMO)?;
                    let name = menu.page().and_then(|p| p.rows.get(row)).map(|r| r.label.clone()).unwrap_or_default();
                    say(g, &alloc::format!("{name}: {MENU_AMMO} rounds"));
                }
            }
            Event::Selected { page: VEHICLE, row } => {
                let what = with_vehicle(g, |v| match row {
                    VEHICLE_REPAIR => v.repair().map(|_| "Repaired"),
                    VEHICLE_FLIP => v.flip_upright().map(|_| "Flipped upright"),
                    VEHICLE_BOOST => v.boost(BOOST_SPEED).map(|_| "Boost"),
                    _ => Ok(""),
                })?;
                say(g, what);
            }
            Event::Toggled { page: VEHICLE, row: VEHICLE_ENTER_SPAWNED, on } => {
                ENTER_SPAWNED.store(on, Ordering::Relaxed);
                say(g, &alloc::format!("Get in spawned vehicles: {}", on_off(on)));
            }
            Event::Toggled { page: VEHICLE, row: VEHICLE_POWER, on } => {
                with_vehicle(g, |v| v.set_power_percent(if on { POWER_PERCENT } else { 0.0 }))?;
                say(g, &alloc::format!("More power: {}", on_off(on)));
            }
            Event::Toggled { page: VEHICLE, row: VEHICLE_ENGINE, on } => {
                with_vehicle(g, |v| v.set_engine_on(on, true, !on))?;
                say(g, &alloc::format!("Engine: {}", on_off(on)));
            }
            Event::Toggled { page: VEHICLE, row: VEHICLE_INVINCIBLE, on } => {
                with_vehicle(g, |v| v.set_invincible(on))?;
                say(g, &alloc::format!("Invincible vehicle: {}", on_off(on)));
            }
            Event::Search { page: SPAWN, text } => {
                let rows = self.list(&text);
                if let Some(page) = menu.page_mut() {
                    page.set_rows(rows);
                }
            }
            Event::Selected { page: SPAWN, row } => {
                if let Some(&model) = self.listed.get(row) {
                    // Close the searchable spawn menu immediately so WASD is not captured by search.
                    menu.close();
                    // A timer step: if the model has to stream in first, it runs again until it is.
                    g.after(0, move |g| spawn(g, model));
                }
            }
            Event::Selected { page: PLAYER, row: PLAYER_CHARACTER } => {
                menu.push(self.character_page());
            }
            Event::Selected { page: PLAYER, row: PLAYER_RELATIONSHIP } => {
                menu.push(Page::new(RELATIONSHIP, "Relationship status", self.relationship_rows()));
            }
            Event::Selected { page: PLAYER, row: PLAYER_CRIMINAL } => {
                menu.push(Page::new(CRIMINAL, "Criminal status", self.criminal_rows()));
            }
            Event::Selected { page: RELATIONSHIP, row: 0 } => {
                if let Some(id) = self.relationship_task.take() {
                    g.cancel(id);
                }
                self.fixed_relationship = None;
                let rows = self.relationship_rows();
                if let Some(page) = menu.page_mut() {
                    page.set_rows(rows);
                }
                say(g, "Relationship: natural");
            }
            Event::Selected { page: RELATIONSHIP, row } => {
                if let Some(&level) = RelationshipLevel::ALL.get(row - 1) {
                    if let Some(id) = self.relationship_task.take() {
                        g.cancel(id);
                    }
                    g.set_relationship_level(level)?;
                    self.fixed_relationship = Some(level);
                    self.relationship_task = Some(g.every(2000, move |g| {
                        let _ = g.set_relationship_level(level);
                        Ok(Flow::Continue)
                    }));
                    let rows = self.relationship_rows();
                    if let Some(page) = menu.page_mut() {
                        page.set_rows(rows);
                    }
                    say(g, &alloc::format!("Relationship: {} (fixed)", level.label()));
                }
            }
            Event::Selected { page: CRIMINAL, row: 0 } => {
                if let Some(id) = self.criminal_task.take() {
                    g.cancel(id);
                }
                self.fixed_criminal = None;
                let rows = self.criminal_rows();
                if let Some(page) = menu.page_mut() {
                    page.set_rows(rows);
                }
                say(g, "Criminal status: natural");
            }
            Event::Selected { page: CRIMINAL, row } => {
                if let Some(&status) = CriminalStatus::ALL.get(row - 1) {
                    if let Some(id) = self.criminal_task.take() {
                        g.cancel(id);
                    }
                    g.set_criminal_status(status)?;
                    self.fixed_criminal = Some(status);
                    self.criminal_task = Some(g.every(2000, move |g| {
                        let _ = g.set_criminal_status(status);
                        Ok(Flow::Continue)
                    }));
                    let rows = self.criminal_rows();
                    if let Some(page) = menu.page_mut() {
                        page.set_rows(rows);
                    }
                    say(g, &alloc::format!("Criminal status: {} (fixed)", status.label()));
                }
            }
            Event::Selected { page: CHARACTER, row } => match row {
                r if r < CHARACTERS.len() => {
                    let (name, model) = CHARACTERS[r];
                    menu.close();
                    // The model may need to stream in first: retried until it is.
                    g.after(0, move |g| match g.set_player_model(model) {
                        Ok(()) => {
                            say(g, &alloc::format!("Playing as {name}"));
                            Ok(())
                        }
                        Err(Error::ModelStreaming) => Err(Error::ModelStreaming),
                        Err(e) => {
                            say(g, &alloc::format!("Couldn't switch to {name}: {e}"));
                            Ok(())
                        }
                    });
                }
                r if r == CHARACTERS.len() => {
                    menu.close();
                    if g.player_model_changed() {
                        g.restore_player_model()?;
                        self.saved_player_ped = None;
                        say(g, "Back to yourself");
                    } else if let Some(addr) = self.saved_player_ped.take() {
                        let target = g.peds().into_iter().find(|p| p.entity().address() == addr);
                        if let Some(orig) = target {
                            g.switch_player_to(&orig)?;
                            say(g, "Back to yourself");
                        } else {
                            say(g, "Original character is no longer loaded");
                        }
                    } else {
                        say(g, "Already playing as yourself");
                    }
                }
                r if r == CHARACTERS.len() + 1 => {
                    menu.push(self.nearby_characters_page(g, WARP_PEDS, "Warp to character")?);
                }
                r if r == CHARACTERS.len() + 2 => {
                    menu.push(self.nearby_characters_page(g, CONTROL_PEDS, "Control character")?);
                }
                _ => {}
            },
            Event::Selected { page: WARP_PEDS, row } => {
                if let Some(&addr) = self.listed_peds.get(row) {
                    if let Some(ped) = g.peds().into_iter().find(|p| p.entity().address() == addr) {
                        let pos = ped.position()? + viper::Vec3::new(1.5, 0.0, 0.5);
                        g.player()?.teleport(pos)?;
                        let label = character_label(ped.model().unwrap_or(Model::from_hash(0)))
                            .unwrap_or("character");
                        say(g, &alloc::format!("Warped to {label}"));
                        menu.close();
                    } else {
                        say(g, "Character despawned");
                    }
                }
            }
            Event::Selected { page: CONTROL_PEDS, row } => {
                if let Some(&addr) = self.listed_peds.get(row) {
                    if let Some(ped) = g.peds().into_iter().find(|p| p.entity().address() == addr) {
                        if self.saved_player_ped.is_none() && !g.player_model_changed() {
                            if let Ok(me) = g.player() {
                                self.saved_player_ped = Some(me.entity().address());
                            }
                        }
                        g.switch_player_to(&ped)?;
                        let label = character_label(ped.model().unwrap_or(Model::from_hash(0)))
                            .unwrap_or("character");
                        say(g, &alloc::format!("Now controlling {label}"));
                        menu.close();
                    } else {
                        say(g, "Character despawned");
                    }
                }
            }
            Event::Selected { page: PLAYER, row: PLAYER_HEAL } => {
                g.player()?.heal()?;
                say(g, "Healed");
            }
            Event::Toggled { page: PLAYER, row, on } => {
                let me = g.player()?;
                let what = match row {
                    PLAYER_INVINCIBLE => me.set_invincible(on).map(|_| "Invincible"),
                    PLAYER_AMMO => me.set_infinite_ammo(on).map(|_| "Infinite ammo"),
                    PLAYER_STAMINA => me.set_infinite_stamina(on).map(|_| "Infinite stamina"),
                    PLAYER_RUN => me.set_run_speed(if on { FAST_RUN } else { 1.0 }).map(|_| "Fast run"),
                    PLAYER_BULLET => me.set_proof(DamageType::BULLET, on).map(|_| "Bulletproof"),
                    PLAYER_FIRE => me.set_proof(DamageType::FIRE, on).map(|_| "Fireproof"),
                    PLAYER_EXPLOSION => me.set_proof(DamageType::EXPLOSION, on).map(|_| "Explosion-proof"),
                    PLAYER_FALL => me.set_proof(DamageType::FALL, on).map(|_| "No fall damage"),
                    PLAYER_RAGDOLL => me.set_can_ragdoll(!on).map(|_| "No ragdoll"),
                    _ => return Ok(()),
                }?;
                say(g, &alloc::format!("{what}: {}", on_off(on)));
            }
            _ => {}
        }
        Ok(())
    }
}

/// The `vehicle` setting.
enum Choice {
    Hash(Model),
    Name(String),
}

/// The model of the nearest vehicle, or the first vehicle-cheat model this build knows when none
/// is near.
/// A 64-bit model hash, as `0x...` or decimal.
fn parse_hash(v: &str) -> Option<Model> {
    let v = v.trim();
    match v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(&hex.replace('_', ""), 16).ok(),
        None => v.parse::<u64>().ok(),
    }
    .map(Model::from_hash)
}

fn nearest_vehicle_model(g: &Game<'_>) -> Result<Model> {
    match g.nearest_vehicle(COPY_RADIUS_M) {
        Ok(v) => v.model(),
        Err(Error::NotFound) => vehicle::CHEAT_TABLE
            .into_iter()
            .find(|&m| g.request_model(m).is_ok())
            .ok_or(Error::NotFound),
        Err(e) => Err(e),
    }
}
