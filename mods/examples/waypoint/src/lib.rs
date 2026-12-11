//! Waypoint: an example VIper mod, and the first mod in the VIper mod store.
//!
//! | Action          | Default | What it does                                                    |
//! |-----------------|---------|-----------------------------------------------------------------|
//! | `save_waypoint` | F10     | Remembers where the player stands and which way they face.      |
//! | `go_waypoint`   | F11     | Takes the player back there (and logs where that is).           |
//!
//! It shows two things a mod in the store does: it lives in its own DLL in the game's `mods`
//! folder, next to any other mod, and its actions share state through an `Rc`.
//!
//! Install it with `viper store install waypoint`, or build it (`./build.sh mods/examples/waypoint`)
//! and copy `viper_waypoint.dll` into the `mods` folder. Rebind the keys in `mods/viper_waypoint.toml`:
//!
//! ```toml
//! [keys]
//! save_waypoint = "Ctrl+F10"
//! go_waypoint = "Ctrl+F11"
//! ```

#![no_std]

extern crate alloc;

use alloc::rc::Rc;
use core::cell::Cell;

use viper::i18n::Strings;
use viper::{Key, Mod, Vec3};

/// Waypoint's in-game text, one table per language the menu can draw (`i18n/*.toml`).
static TR: Strings = Strings::new(&[
    ("en", include_str!("../i18n/en.toml")),
    ("es", include_str!("../i18n/es.toml")),
    ("pt-BR", include_str!("../i18n/pt-BR.toml")),
    ("fr", include_str!("../i18n/fr.toml")),
    ("de", include_str!("../i18n/de.toml")),
    ("it", include_str!("../i18n/it.toml")),
    ("ru", include_str!("../i18n/ru.toml")),
    ("pl", include_str!("../i18n/pl.toml")),
    ("tr", include_str!("../i18n/tr.toml")),
    ("uk", include_str!("../i18n/uk.toml")),
    ("nl", include_str!("../i18n/nl.toml")),
    ("cs", include_str!("../i18n/cs.toml")),
    ("sv", include_str!("../i18n/sv.toml")),
    ("da", include_str!("../i18n/da.toml")),
    ("nb", include_str!("../i18n/nb.toml")),
    ("fi", include_str!("../i18n/fi.toml")),
    ("ro", include_str!("../i18n/ro.toml")),
    ("hu", include_str!("../i18n/hu.toml")),
    ("el", include_str!("../i18n/el.toml")),
    ("id", include_str!("../i18n/id.toml")),
    ("vi", include_str!("../i18n/vi.toml")),
]);

viper::register!(register);

fn register(m: &mut Mod) {
    let saved: Rc<Cell<Option<(Vec3, f32)>>> = Rc::new(Cell::new(None));

    let slot = saved.clone();
    m.action("save_waypoint", Key::F10, move |g| {
        let me = g.player()?;
        let (p, h) = (me.position()?, me.heading()?);
        slot.set(Some((p, h)));
        viper::log!("waypoint saved at ({:.1}, {:.1}, {:.1})", p.x, p.y, p.z);
        Ok(())
    });

    m.action("go_waypoint", Key::F11, move |g| {
        let Some((p, h)) = saved.get() else {
            viper::log!("go_waypoint: no waypoint saved yet");
            let _ = g.notify(&TR.t("waypoint.none_saved"));
            return Ok(());
        };
        let me = g.player()?;
        me.teleport(p)?;
        me.set_heading(h)?;
        viper::log!("back at the waypoint ({:.1}, {:.1}, {:.1})", p.x, p.y, p.z);
        Ok(())
    });
}
