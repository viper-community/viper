//! PlayStation Button Prompts (`viper_ps_button_prompts`): replaces GTA VI's Xbox controller
//! button prompts with authentic PlayStation glyphs (`✕ ○ □ △`, `L1/L2/L3`, `R1/R2/R3`,
//! `Touchpad`, `Options`) in both **PS5 (Monochrome)** and **PS4 (Classic Colors)** styles.
//!
//! Coexists cleanly with `viper_kbm` (Default Mod K&M): when using a PlayStation controller,
//! PlayStation glyphs appear; when using Keyboard & Mouse, K&M keycaps remain active.
//!
//! Settings (`[mod]` in `mods/viper_ps_button_prompts.toml`):
//! * `enabled`: `"true"` (default) or `"false"`
//! * `style`: `"ps5"` (default, monochrome) or `"ps4"` (classic colors)

#![cfg_attr(not(test), no_std)]

extern crate alloc;

mod hooks;
mod icon_movie;
mod ps_art;

use alloc::format;
use alloc::vec;

use ps_art::PsStyle;
use viper::menu::{Event, Menu, MenuHandler, Page, Row};
use viper::{Game, Mod, Result};

#[cfg(not(test))]
viper::register!(register);

const PAGE_MAIN: u32 = 1;
const ROW_ENABLED: usize = 0;
const ROW_STYLE: usize = 1;

fn is_disabled_str(s: &str) -> bool {
    let t = s.trim();
    t == "0" || t.eq_ignore_ascii_case("false") || t.eq_ignore_ascii_case("off")
}

fn save_settings(g: &Game<'_>) {
    let settings = g.settings();
    let _ = settings.set("enabled", if hooks::is_enabled() { "true" } else { "false" });
    let _ = settings.set("style", hooks::current_style().as_str());
    let _ = settings.save();
}

struct PsPromptsMenu;

impl PsPromptsMenu {
    fn build_main() -> Page {
        let enabled = hooks::is_enabled();
        let style = hooks::current_style();
        let status = if enabled { "ON" } else { "OFF" };
        let coexist_note = if hooks::is_chained_on_kbm() {
            "Coexists with K&M prompts (switches automatically when using controller)."
        } else {
            "Replaces Xbox A/B/X/Y, LB/LT/RB/RT, LS/RS, View & Menu prompts."
        };

        let rows = vec![
            Row::toggle("PlayStation Prompts", enabled).description(coexist_note),
            Row::action("Icon Style")
                .detail(style.label())
                .description("Switch between PS5 DualSense monochrome and PS4 classic colored face buttons."),
        ];
        Page::new(PAGE_MAIN, format!("PS Button Prompts v0.1.1 ({status})"), rows)
    }

    fn refresh(menu: &mut Menu) {
        let page = Self::build_main();
        if let Some(p) = menu.page_mut() {
            p.title = page.title;
            p.set_rows(page.rows);
        }
    }
}

impl MenuHandler for PsPromptsMenu {
    fn open(&mut self, _g: &Game<'_>) -> Result<Page> {
        Ok(Self::build_main())
    }

    fn event(&mut self, g: &Game<'_>, menu: &mut Menu, event: Event) -> Result<()> {
        match event {
            Event::Toggled {
                page: PAGE_MAIN,
                row: ROW_ENABLED,
                on,
            } => {
                hooks::set_enabled(on);
                save_settings(g);
                let _ = g.notify(if on {
                    "PlayStation Prompts: ON"
                } else {
                    "PlayStation Prompts: OFF (Xbox prompts restored)"
                });
                Self::refresh(menu);
            }
            Event::Selected {
                page: PAGE_MAIN,
                row: ROW_STYLE,
            } => {
                let next = hooks::current_style().toggle();
                hooks::set_style(next);
                save_settings(g);
                let _ = g.notify(&format!("PlayStation Prompts: {}", next.label()));
                Self::refresh(menu);
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg_attr(test, allow(dead_code))]
fn register(m: &mut Mod) {
    m.description("PlayStation (PS5 / PS4) button prompt icons for GTA VI.")
        .author("VIper");

    let enabled = !m.setting("enabled").is_some_and(is_disabled_str);
    let style = m.setting("style").map(PsStyle::parse).unwrap_or(PsStyle::Ps5);
    hooks::set_enabled(enabled);
    hooks::set_style(style);

    let base = viper::hooks::game_base();
    let size = viper::hooks::game_size();
    if base != 0 && size != 0 {
        // SAFETY: `base..base + size` is the mapped Scarlett 1.0.2.1 game image.
        if let Err(e) = unsafe { hooks::install(base, size) } {
            viper::log!("ps-prompts: hook install failed: {e}");
        }
    }

    m.mod_menu(PsPromptsMenu);

    m.unbound_action("toggle", |g| {
        let on = !hooks::is_enabled();
        hooks::set_enabled(on);
        save_settings(g);
        g.notify(if on {
            "PlayStation Prompts: ON"
        } else {
            "PlayStation Prompts: OFF"
        })
    });

    m.unbound_action("cycle_style", |g| {
        let next = hooks::current_style().toggle();
        hooks::set_style(next);
        save_settings(g);
        g.notify(&format!("PlayStation Prompts: {}", next.label()))
    });

    m.on_unload(|_| {
        hooks::set_enabled(false);
        Ok(())
    });
}
